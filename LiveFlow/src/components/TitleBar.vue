<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Search,
  Minus,
  Square,
  X,
  CornerDownLeft,
  Sun,
  Moon,
  Settings,
  PanelLeftOpen,
} from "lucide-vue-next";
import { useAppStore } from "../stores/app";
import { useTheme } from "../composables/useTheme";
import { useSlidingIndicator } from "../composables/useSlidingIndicator";
import { tauriBridge } from "../api/client";
import VeloLogo from "./VeloLogo.vue";
import PlatformIcon from "./PlatformIcon.vue";
import {
  PLATFORM_LIST,
  PLATFORM_META,
  detectPlatformFromInput,
  type PlatformType,
} from "../types";

const store = useAppStore();
const { isDark, toggleTheme } = useTheme();
const roomInput = ref("");
const searchPlatform = ref<PlatformType>(store.config.default_platform || "huya");
const searchPlatTrackRef = ref<HTMLElement | null>(null);
const searchPlatInd = useSlidingIndicator(searchPlatTrackRef, {
  activeSelector: '[aria-pressed="true"]',
  mode: "pill",
});
let lastNonSettingsPage: "home" | "live" = "home";

const liveFavCount = computed(
  () => store.favorites.filter((f) => f.live_info?.is_live).length
);

const contextTitle = computed(() => {
  if (store.activePage === "settings") return "偏好设置";
  if (store.activePage === "live") return "正在播放";
  return store.homeTab === "discover" ? "直播广场" : "我的关注";
});

watch(
  () => store.activePage,
  (val) => {
    if (val === "home" || val === "live") {
      lastNonSettingsPage = val;
    }
  }
);

watch(
  () => store.config.default_platform,
  (val) => {
    if (val && !roomInput.value.trim()) {
      searchPlatform.value = val;
    }
  }
);

watch(
  () => store.discoverPlatform,
  (val) => {
    if (val && !roomInput.value.trim()) {
      searchPlatform.value = val;
    }
  }
);

watch(searchPlatform, () => {
  searchPlatInd.update();
});

watch(
  () => [store.isFullscreen, store.isMiniMode, store.isWindowFullscreen],
  ([fs, mini, wfs]) => {
    if (!fs && !mini && !wfs) {
      searchPlatInd.update(true);
    }
  }
);

function onSearchInput() {
  const detected = detectPlatformFromInput(roomInput.value, searchPlatform.value);
  if (detected !== searchPlatform.value) {
    searchPlatform.value = detected;
  }
}

function isDirectRoomInput(val: string): boolean {
  const low = val.toLowerCase();
  if (
    low.includes("huya.com") ||
    low.includes("douyu.com") ||
    low.includes("bilibili.com") ||
    low.includes("b23.tv") ||
    low.startsWith("http://") ||
    low.startsWith("https://")
  ) {
    return true;
  }
  return /^\d{1,12}$/.test(val);
}

function handleQuickOpen() {
  const val = roomInput.value.trim();
  if (!val) return;
  if (isDirectRoomInput(val)) {
    const plat = detectPlatformFromInput(val, searchPlatform.value);
    searchPlatform.value = plat;
    store.closeSearchPanel();
    store.openRoom(val, undefined, plat);
    roomInput.value = "";
  } else {
    store.runStreamerSearch(val, searchPlatform.value);
  }
}

function toggleSettingsPage() {
  if (store.activePage === "settings") {
    store.setActivePage(lastNonSettingsPage);
  } else {
    store.setActivePage("settings");
  }
}

async function minimizeWin() {
  if (!tauriBridge.isTauri()) return;
  await getCurrentWindow().minimize();
}

async function toggleMaxWin() {
  if (!tauriBridge.isTauri()) return;
  await getCurrentWindow().toggleMaximize();
}

async function closeWin() {
  await store.requestCloseApp();
}
</script>

<template>
  <header
    v-show="!store.isFullscreen && !store.isMiniMode && !store.isWindowFullscreen"
    data-tauri-drag-region
    class="theme-surface h-[54px] shrink-0 bg-[var(--bg-chrome)] border-b border-[var(--border-subtle)] flex items-center justify-between px-3.5 gap-3 select-none z-20"
    @dblclick.self="toggleMaxWin"
  >
    <!-- 左侧：侧栏收折时显示「展开按钮 + 方案 B 轻盈品牌与导航」；侧栏展开时显示清爽当前页面上下文 -->
    <div
      data-tauri-drag-region
      class="flex items-center gap-2.5 shrink-0 min-w-0"
      @dblclick.self="toggleMaxWin"
    >
      <template v-if="store.leftRailCollapsed">
        <button
          type="button"
          title="展开左侧导航栏"
          aria-label="展开左侧导航栏"
          class="w-[30px] h-[30px] rounded-lg hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] inline-flex items-center justify-center transition-colors cursor-pointer shrink-0"
          @click="store.toggleLeftRail()"
        >
          <PanelLeftOpen class="w-[15px] h-[15px]" />
        </button>

        <button
          type="button"
          title="返回直播广场"
          class="inline-flex items-center gap-2 text-[var(--text-primary)] hover:opacity-85 transition-opacity cursor-pointer shrink-0 mr-1"
          @click="store.navigateToDiscover()"
        >
          <VeloLogo :size="21" />
          <span class="inline-flex items-baseline gap-1.5 whitespace-nowrap">
            <span class="font-display text-[14.5px] font-bold tracking-[0.02em]">流帧直播</span>
            <span class="hidden xl:inline font-serif-editorial text-[12px] text-[var(--text-secondary)]">Velo Live</span>
          </span>
        </button>

        <!-- 方案 B 标志性无边框文字导航（直播间双层顶栏体验，窄窗口自动紧凑绝不重叠） -->
        <nav aria-label="快捷导航" class="flex items-center gap-3 lg:gap-5 shrink-0 whitespace-nowrap">
          <button
            type="button"
            class="top-text-nav whitespace-nowrap"
            :class="store.activePage === 'home' && store.homeTab === 'discover' ? 'is-active' : ''"
            @click="store.navigateToDiscover()"
          >
            <span class="top-nav-label">
              发现
              <span class="top-nav-dot" aria-hidden="true" />
            </span>
          </button>
          <button
            type="button"
            class="top-text-nav whitespace-nowrap"
            :class="store.activePage === 'home' && store.homeTab === 'favorites' ? 'is-active' : ''"
            @click="store.navigateToFavorites()"
          >
            <span class="top-nav-label">
              关注
              <span class="top-nav-dot" aria-hidden="true" />
            </span>
            <span
              v-if="liveFavCount > 0 || store.favorites.length > 0"
              class="text-[10.5px] tabular-nums px-1.5 h-[17px] leading-[17px] rounded-full bg-[var(--bg-surface-alt)] text-[var(--text-muted)]"
            >
              {{ liveFavCount > 0 ? liveFavCount : store.favorites.length }}
            </span>
          </button>
          <button
            type="button"
            class="top-text-nav whitespace-nowrap"
            :class="store.activePage === 'live' ? 'is-active' : ''"
            @click="store.setActivePage('live')"
          >
            <span
              v-if="['playing', 'starting', 'compiling_trt'].includes(store.playerState)"
              class="w-1.5 h-1.5 rounded-full bg-[var(--accent)]"
            />
            <span class="top-nav-label">
              正在播放
              <span class="top-nav-dot" aria-hidden="true" />
            </span>
          </button>
        </nav>
      </template>

      <template v-else>
        <div class="flex items-center gap-2.5 min-w-0">
          <span class="font-display text-[15px] font-bold tracking-[-0.01em] text-[var(--text-primary)] truncate">
            {{ contextTitle }}
          </span>
          <span
            v-if="store.activePage === 'home' && store.homeTab === 'discover'"
            class="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full bg-[var(--bg-surface-alt)] text-[11.5px] font-medium text-[var(--text-secondary)] shrink-0"
          >
            <PlatformIcon :platform="store.discoverPlatform" :size="13" />
            <span>{{ PLATFORM_META[store.discoverPlatform].name }}</span>
          </span>
        </div>
      </template>
    </div>

    <!-- 中央：方案 B 温润无边界胶囊搜索（窄窗口自动收缩宽度，永不与导航重叠） -->
    <form
      class="flex-1 min-w-[180px] max-w-[440px] mx-auto h-9 rounded-full bg-[var(--bg-input)] border border-[var(--border-subtle)] focus-within:border-[var(--accent-border)] focus-within:bg-[var(--bg-surface)] focus-within:ring-2 focus-within:ring-[var(--accent-soft)] pl-1 pr-2.5 flex items-center gap-1.5 transition-all duration-200 overflow-hidden"
      @submit.prevent="handleQuickOpen"
    >
      <div
        ref="searchPlatTrackRef"
        role="group"
        aria-label="搜索平台切换"
        class="relative inline-flex items-center gap-0.5 shrink-0 isolate"
      >
        <span
          class="search-plat-thumb"
          :class="searchPlatInd.ready.value ? 'is-ready' : ''"
          :style="searchPlatInd.style.value"
          aria-hidden="true"
        />
        <button
          v-for="p in PLATFORM_LIST"
          :key="p.id"
          type="button"
          :title="p.name"
          :aria-pressed="searchPlatform === p.id"
          class="relative z-10 h-7 px-2 rounded-full text-[11.5px] whitespace-nowrap transition-colors duration-200 cursor-pointer"
          :class="
            searchPlatform === p.id
              ? 'text-[var(--text-primary)] font-semibold'
              : 'text-[var(--text-muted)] font-medium hover:text-[var(--text-primary)]'
          "
          @click="searchPlatform = p.id"
        >
          {{ p.short }}
        </button>
      </div>

      <span class="w-px h-3.5 bg-[var(--border-strong)] shrink-0" aria-hidden="true" />
      <Search class="w-3.5 h-3.5 text-[var(--text-muted)] shrink-0 ml-0.5" />

      <input
        v-model="roomInput"
        type="text"
        placeholder="搜主播名、房间号或粘贴直播间链接…"
        class="flex-1 min-w-0 bg-transparent text-[12.5px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none"
        @input="onSearchInput"
      />

      <button
        v-if="roomInput.trim()"
        type="submit"
        title="回车搜索主播或直达房间"
        class="p-1 rounded-full text-[var(--accent-text)] hover:bg-[var(--accent-soft)] transition-colors cursor-pointer shrink-0"
      >
        <CornerDownLeft class="w-3.5 h-3.5" />
      </button>
    </form>

    <!-- 右侧：明暗切换 + 设置 + Windows 原生极简三键 -->
    <div
      data-tauri-drag-region
      class="flex items-center justify-end gap-1 shrink-0"
      @dblclick.self="toggleMaxWin"
    >
      <button
        type="button"
        :title="isDark ? '切换为温润亚麻浅色' : '切换为丝绒暗影院深色'"
        :aria-label="isDark ? '切换为浅色模式' : '切换为深色模式'"
        class="w-8 h-8 rounded-[9px] hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center transition-colors cursor-pointer"
        @click="toggleTheme"
      >
        <Transition name="theme-icon" mode="out-in">
          <Sun v-if="isDark" key="sun" class="w-[15px] h-[15px]" />
          <Moon v-else key="moon" class="w-[15px] h-[15px]" />
        </Transition>
      </button>

      <button
        type="button"
        title="偏好设置"
        aria-label="偏好设置"
        class="w-8 h-8 rounded-[9px] flex items-center justify-center transition-colors cursor-pointer"
        :class="
          store.activePage === 'settings'
            ? 'bg-[var(--accent-soft)] text-[var(--accent-text)]'
            : 'hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
        "
        @click="toggleSettingsPage"
      >
        <Settings class="w-[15px] h-[15px]" />
      </button>

      <div class="w-px h-3.5 bg-[var(--border-subtle)] mx-1.5" />

      <button
        type="button"
        title="最小化"
        class="w-[30px] h-7 rounded-lg hover:bg-[var(--bg-hover)] text-[var(--text-muted)] hover:text-[var(--text-primary)] flex items-center justify-center transition-colors cursor-pointer"
        @click="minimizeWin"
      >
        <Minus class="w-3.5 h-3.5" />
      </button>
      <button
        type="button"
        title="最大化 / 还原"
        class="w-[30px] h-7 rounded-lg hover:bg-[var(--bg-hover)] text-[var(--text-muted)] hover:text-[var(--text-primary)] flex items-center justify-center transition-colors cursor-pointer"
        @click="toggleMaxWin"
      >
        <Square class="w-3 h-3" />
      </button>
      <button
        type="button"
        title="关闭软件"
        class="w-[30px] h-7 rounded-lg hover:bg-[var(--heart-soft)] text-[var(--text-muted)] hover:text-[var(--heart)] flex items-center justify-center transition-colors cursor-pointer"
        @click="closeWin"
      >
        <X class="w-4 h-4" />
      </button>
    </div>
  </header>
</template>

<style scoped>
.top-text-nav {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 36px;
  font-size: 13.5px;
  font-weight: 500;
  color: var(--text-secondary);
  transition: color 0.18s ease;
  cursor: pointer;
}
.top-text-nav:hover,
.top-text-nav.is-active {
  color: var(--text-primary);
}
.top-text-nav.is-active {
  font-weight: 600;
}
.top-nav-label {
  position: relative;
  display: inline-flex;
  align-items: center;
  height: 100%;
}
.top-nav-dot {
  position: absolute;
  left: 50%;
  bottom: 0;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--accent);
  transform: translateX(-50%) scale(0);
  opacity: 0;
  transition: transform 0.24s cubic-bezier(0.34, 1.56, 0.64, 1), opacity 0.18s ease;
}
.top-text-nav.is-active .top-nav-dot {
  transform: translateX(-50%) scale(1);
  opacity: 1;
}

.search-plat-thumb {
  position: absolute;
  top: 0;
  left: 0;
  z-index: 0;
  border-radius: 9999px;
  background: var(--bg-surface);
  box-shadow: var(--nav-pill-shadow);
  pointer-events: none;
  will-change: transform, width;
}
.search-plat-thumb.is-ready {
  transition:
    transform 0.28s cubic-bezier(0.22, 1, 0.36, 1),
    width 0.28s cubic-bezier(0.22, 1, 0.36, 1),
    opacity 0.18s ease,
    background-color 0.22s ease;
}

.theme-icon-enter-active,
.theme-icon-leave-active {
  transition: opacity 0.16s ease, transform 0.22s cubic-bezier(0.22, 1, 0.36, 1);
}
.theme-icon-enter-from {
  opacity: 0;
  transform: rotate(-35deg) scale(0.75);
}
.theme-icon-leave-to {
  opacity: 0;
  transform: rotate(35deg) scale(0.75);
}

@media (prefers-reduced-motion: reduce) {
  .top-nav-dot,
  .search-plat-thumb.is-ready,
  .theme-icon-enter-active,
  .theme-icon-leave-active {
    transition-duration: 0.06s;
  }
}
</style>
