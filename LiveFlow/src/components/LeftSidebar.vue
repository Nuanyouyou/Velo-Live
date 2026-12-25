<script setup lang="ts">
import { computed } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { PanelLeftClose, LayoutGrid, Heart, Tv, Settings, Sun, Moon } from "lucide-vue-next";
import { useAppStore } from "../stores/app";
import { useTheme } from "../composables/useTheme";
import { tauriBridge } from "../api/client";
import { ENGINE_OPTIONS } from "../types";
import VeloLogo from "./VeloLogo.vue";
import PlatformIcon from "./PlatformIcon.vue";

const store = useAppStore();
const { isDark, setThemeMode } = useTheme();

const isHiddenByMode = computed(
  () => store.isFullscreen || store.isMiniMode || store.isWindowFullscreen
);

const liveFavCount = computed(
  () => store.favorites.filter((f) => f.live_info?.is_live).length
);

const activeEngineShort = computed(() => {
  return ENGINE_OPTIONS.find((e) => e.id === store.config.engine.engine)?.short || "DRBA 120";
});

const nowPlayingSub = computed(() => {
  const fps = store.telemetry.out_fps > 1 ? Math.round(store.telemetry.out_fps) : 120;
  return `${activeEngineShort.value} · ${fps} fps`;
});

const isPlayingActive = computed(() =>
  ["starting", "compiling_trt", "playing"].includes(store.playerState)
);

async function toggleMaxWin() {
  if (!tauriBridge.isTauri()) return;
  await getCurrentWindow().toggleMaximize();
}
</script>

<template>
  <aside
    v-show="!isHiddenByMode"
    aria-label="主导航侧栏"
    class="left-rail theme-surface shrink-0 h-full bg-[var(--bg-rail)] border-r border-[var(--border-subtle)] flex flex-col select-none overflow-hidden z-30"
    :class="store.leftRailCollapsed ? 'is-collapsed' : ''"
  >
    <!-- 顶部品牌与侧栏折叠按钮 -->
    <div
      data-tauri-drag-region
      class="h-[54px] shrink-0 px-3 pl-4 flex items-center justify-between gap-2"
      @dblclick.self="toggleMaxWin"
    >
      <button
        type="button"
        title="返回直播广场"
        class="inline-flex items-center gap-2.5 text-[var(--text-primary)] hover:opacity-85 transition-opacity cursor-pointer"
        @click="store.navigateToDiscover()"
      >
        <VeloLogo :size="22" />
        <span class="inline-flex items-baseline gap-1.5">
          <span class="font-display text-[15px] font-bold tracking-[0.02em]">流帧直播</span>
          <span class="font-serif-editorial text-[12px] text-[var(--text-secondary)]">Velo Live</span>
        </span>
      </button>

      <button
        type="button"
        title="收起左侧导航栏"
        aria-label="收起左侧导航栏"
        class="w-[30px] h-[30px] rounded-lg hover:bg-[var(--bg-rail-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] inline-flex items-center justify-center transition-colors cursor-pointer"
        @click="store.toggleLeftRail()"
      >
        <PanelLeftClose class="w-[15px] h-[15px]" />
      </button>
    </div>

    <!-- 中部导航组 -->
    <div class="flex-1 min-h-0 overflow-y-auto px-2.5 pt-1.5 pb-3 space-y-5">
      <div class="space-y-0.5">
        <div class="px-2.5 pb-1.5 text-[11px] font-semibold tracking-[0.04em] text-[var(--text-muted)]">
          探索与观看
        </div>

        <button
          type="button"
          class="rail-nav-btn"
          :class="store.activePage === 'home' && store.homeTab === 'discover' ? 'is-active' : ''"
          @click="store.navigateToDiscover()"
        >
          <LayoutGrid class="rail-nav-icon w-[15px] h-[15px]" />
          <span class="flex-1 text-left truncate">直播广场</span>
        </button>

        <button
          type="button"
          class="rail-nav-btn"
          :class="store.activePage === 'home' && store.homeTab === 'favorites' ? 'is-active' : ''"
          @click="store.navigateToFavorites()"
        >
          <Heart class="rail-nav-icon w-[15px] h-[15px]" />
          <span class="flex-1 text-left truncate">我的关注</span>
          <span
            v-if="liveFavCount > 0 || store.favorites.length > 0"
            class="text-[11px] font-semibold tabular-nums px-1.5 h-[18px] leading-[18px] rounded-full transition-colors"
            :class="
              store.activePage === 'home' && store.homeTab === 'favorites'
                ? 'bg-[var(--accent-soft)] text-[var(--accent-text)]'
                : 'bg-[var(--bg-surface-alt)] text-[var(--text-secondary)]'
            "
          >
            {{ liveFavCount > 0 ? liveFavCount : store.favorites.length }}
          </span>
        </button>

        <button
          type="button"
          class="rail-nav-btn"
          :class="store.activePage === 'live' ? 'is-active' : ''"
          @click="store.setActivePage('live')"
        >
          <Tv class="rail-nav-icon w-[15px] h-[15px]" />
          <span class="flex-1 text-left truncate">正在播放</span>
          <span
            v-if="isPlayingActive"
            class="w-1.5 h-1.5 rounded-full bg-[var(--live-green)] shrink-0"
          />
        </button>
      </div>

      <!-- 直播平台快捷直达 -->
      <div class="space-y-0.5">
        <div class="px-2.5 pb-1.5 text-[11px] font-semibold tracking-[0.04em] text-[var(--text-muted)]">
          直播平台
        </div>

        <button
          v-for="p in store.enabledDiscoverPlatforms"
          :key="p.id"
          type="button"
          class="rail-plat-btn"
          :class="
            store.activePage === 'home' &&
            store.homeTab === 'discover' &&
            store.discoverPlatform === p.id
              ? 'is-selected'
              : ''
          "
          @click="store.navigateToDiscover(p.id)"
        >
          <PlatformIcon :platform="p.id" :size="16" class="shrink-0" />
          <span class="flex-1 text-left flex items-center">
            <span class="grid grid-cols-4 w-[4em] items-center leading-none">
              <span
                v-for="(ch, ci) in Array.from(p.name)"
                :key="ci"
                class="inline-flex items-center justify-center h-[1em]"
              >
                <span
                  :class="
                    /^[A-Za-z]$/.test(ch)
                      ? 'inline-block scale-x-[1.18] -translate-y-[0.5px] font-semibold'
                      : 'inline-block'
                  "
                >{{ ch }}</span>
              </span>
            </span>
          </span>
          <span
            class="w-[5px] h-[5px] rounded-full bg-[var(--accent)] transition-opacity"
            :class="
              store.activePage === 'home' &&
              store.homeTab === 'discover' &&
              store.discoverPlatform === p.id
                ? 'opacity-100'
                : 'opacity-0'
            "
          />
        </button>
      </div>
    </div>

    <!-- 底部固定：迷你正在播放卡 + 偏好设置 + 浅/深外观双态切换 -->
    <div class="p-2.5 pt-2 space-y-2 shrink-0">
      <button
        v-if="store.currentRoom"
        type="button"
        title="回到正在播放的直播间"
        class="w-full p-2 rounded-[11px] bg-[var(--bg-surface)] border border-[var(--border-subtle)] hover:border-[var(--border-strong)] flex items-center gap-2.5 text-left transition-all cursor-pointer"
        style="box-shadow: var(--card-shadow);"
        @click="store.setActivePage('live')"
      >
        <img
          v-if="store.currentRoom.avatar"
          :src="store.currentRoom.avatar"
          alt=""
          class="w-[30px] h-[30px] rounded-full object-cover shrink-0 bg-[var(--bg-surface-alt)]"
          referrerpolicy="no-referrer"
        />
        <div
          v-else
          class="w-[30px] h-[30px] rounded-full bg-[var(--accent-soft)] text-[var(--accent-text)] text-xs font-semibold flex items-center justify-center shrink-0"
        >
          {{ store.currentRoom.streamer.slice(0, 1) }}
        </div>
        <div class="flex-1 min-w-0">
          <div class="text-[12.5px] font-semibold text-[var(--text-primary)] truncate leading-tight">
            {{ store.currentRoom.streamer }}
          </div>
          <div class="text-[10.5px] text-[var(--text-muted)] font-mono-tech truncate mt-0.5">
            {{ nowPlayingSub }}
          </div>
        </div>
        <span class="rail-eq" :class="isPlayingActive ? 'is-live' : ''" aria-hidden="true">
          <i /><i /><i />
        </span>
      </button>

      <div class="h-px bg-[var(--border-subtle)] mx-0.5" />

      <button
        type="button"
        class="rail-nav-btn"
        :class="store.activePage === 'settings' ? 'is-active' : ''"
        @click="store.setActivePage('settings')"
      >
        <Settings class="rail-nav-icon w-[15px] h-[15px]" />
        <span class="flex-1 text-left truncate">偏好设置</span>
      </button>

      <div
        role="group"
        aria-label="外观模式切换"
        class="theme-seg-track relative grid grid-cols-2 p-[3px] rounded-[10px] bg-[var(--bg-surface-alt)] isolate"
      >
        <span
          class="theme-seg-thumb"
          :class="isDark ? 'is-dark' : ''"
          aria-hidden="true"
        />
        <button
          type="button"
          :aria-pressed="!isDark"
          class="relative z-10 h-[27px] rounded-[7.5px] inline-flex items-center justify-center gap-1.5 text-[12px] transition-colors duration-200 cursor-pointer"
          :class="
            !isDark
              ? 'text-[var(--text-primary)] font-semibold'
              : 'text-[var(--text-secondary)] font-medium hover:text-[var(--text-primary)]'
          "
          @click="setThemeMode('light')"
        >
          <Sun
            class="w-3 h-3 transition-transform duration-300"
            :class="!isDark ? 'rotate-0 scale-105 text-[var(--accent)]' : '-rotate-45 scale-95'"
          />
          <span>浅色</span>
        </button>
        <button
          type="button"
          :aria-pressed="isDark"
          class="relative z-10 h-[27px] rounded-[7.5px] inline-flex items-center justify-center gap-1.5 text-[12px] transition-colors duration-200 cursor-pointer"
          :class="
            isDark
              ? 'text-[var(--text-primary)] font-semibold'
              : 'text-[var(--text-secondary)] font-medium hover:text-[var(--text-primary)]'
          "
          @click="setThemeMode('dark')"
        >
          <Moon
            class="w-3 h-3 transition-transform duration-300"
            :class="isDark ? 'rotate-0 scale-105 text-[var(--accent)]' : 'rotate-12 scale-95'"
          />
          <span>深色</span>
        </button>
      </div>
    </div>
  </aside>
</template>

<style scoped>
.left-rail {
  width: 216px;
  min-width: 216px;
  transition:
    width 0.24s cubic-bezier(0.22, 1, 0.36, 1),
    min-width 0.24s cubic-bezier(0.22, 1, 0.36, 1),
    opacity 0.18s ease,
    border-color 0.2s ease;
}

.left-rail.is-collapsed {
  width: 0;
  min-width: 0;
  opacity: 0;
  border-right-color: transparent;
  pointer-events: none;
}

.rail-nav-btn,
.rail-plat-btn {
  width: 100%;
  height: 34px;
  padding: 0 10px;
  border-radius: 9px;
  display: flex;
  align-items: center;
  gap: 9px;
  font-size: 13px;
  font-weight: 500;
  color: var(--text-secondary);
  transition: background-color 0.15s ease, color 0.15s ease, box-shadow 0.15s ease;
  white-space: nowrap;
  cursor: pointer;
}

.rail-nav-btn:hover,
.rail-plat-btn:hover {
  background: var(--bg-rail-hover);
  color: var(--text-primary);
}

.rail-nav-btn.is-active {
  background: var(--bg-rail-active);
  box-shadow: var(--rail-active-shadow);
  color: var(--accent-text);
  font-weight: 600;
}

.rail-nav-icon {
  flex-shrink: 0;
  color: var(--text-muted);
  transition: color 0.15s ease;
}
.rail-nav-btn:hover .rail-nav-icon {
  color: var(--text-primary);
}
.rail-nav-btn.is-active .rail-nav-icon {
  color: var(--accent);
}

.rail-plat-btn.is-selected {
  background: var(--bg-rail-hover);
  color: var(--text-primary);
  font-weight: 600;
}

.rail-eq {
  display: inline-flex;
  align-items: flex-end;
  gap: 2px;
  height: 12px;
  flex-shrink: 0;
}
.rail-eq i {
  display: block;
  width: 2.2px;
  border-radius: 99px;
  background: var(--accent);
}
.rail-eq i:nth-child(1) {
  height: 6px;
  opacity: 0.7;
}
.rail-eq i:nth-child(2) {
  height: 11px;
}
.rail-eq i:nth-child(3) {
  height: 8px;
  opacity: 0.85;
}
.rail-eq.is-live i:nth-child(1) {
  animation: velo-eq 1.1s ease-in-out infinite alternate;
}
.rail-eq.is-live i:nth-child(2) {
  animation: velo-eq 0.85s ease-in-out infinite alternate-reverse;
}
.rail-eq.is-live i:nth-child(3) {
  animation: velo-eq 1.25s ease-in-out infinite alternate;
}

@keyframes velo-eq {
  0% {
    transform: scaleY(0.45);
  }
  100% {
    transform: scaleY(1);
  }
}

.theme-seg-thumb {
  position: absolute;
  top: 3px;
  bottom: 3px;
  left: 3px;
  width: calc(50% - 3px);
  border-radius: 7.5px;
  background: var(--bg-surface);
  box-shadow: var(--nav-pill-shadow);
  transform: translate3d(0, 0, 0);
  transition:
    transform 0.3s cubic-bezier(0.22, 1, 0.36, 1),
    background-color 0.22s ease,
    box-shadow 0.22s ease;
  pointer-events: none;
  z-index: 0;
  will-change: transform;
}
.theme-seg-thumb.is-dark {
  transform: translate3d(100%, 0, 0);
}

@media (prefers-reduced-motion: reduce) {
  .left-rail,
  .theme-seg-thumb {
    transition-duration: 0.06s;
  }
  .rail-eq.is-live i {
    animation: none;
  }
}
</style>
