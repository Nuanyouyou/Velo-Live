<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import {
  Play,
  Plus,
  RefreshCw,
  Trash2,
  Eye,
  Sparkles,
  Loader2,
  ChevronDown,
  ChevronUp,
  Search,
  X,
  ArrowUpRight,
} from "lucide-vue-next";
import { useAppStore } from "../stores/app";
import { useSlidingIndicator } from "../composables/useSlidingIndicator";
import { api } from "../api/client";
import PlatformIcon from "../components/PlatformIcon.vue";
import {
  ENGINE_OPTIONS,
  PLATFORM_LIST,
  PLATFORM_META,
  detectPlatformFromInput,
  type CategoryGroup,
  type DiscoverRoom,
  type FavoriteRoom,
  type PlatformType,
} from "../types";

interface CategoryRoomsEntry {
  rooms: DiscoverRoom[];
  page: number;
  totalPages: number;
  fetchedAt: number;
}

interface PlatformDiscoverCache {
  initialized: boolean;
  groups: CategoryGroup[];
  activeGroupId: string;
  selectedCatId: string;
  selectedCatName: string;
  displayCatId: string;
  displayCatName: string;
  spotlightRoom: DiscoverRoom | null;
  roomsByCat: Record<string, CategoryRoomsEntry>;
  rooms: DiscoverRoom[];
  page: number;
  totalPages: number;
}

const CAT_CACHE_TTL_MS = 60_000;

function defaultCatId(p: PlatformType): string {
  return p === "bilibili" ? "0:0" : "0";
}

function pickSpotlightRoom(list: DiscoverRoom[]): DiscoverRoom | null {
  if (!list.length) return null;
  const rank50 = list.find((r) => r.bluray_rate === "50M");
  if (rank50) return rank50;
  const rank30 = list.find((r) => r.bluray_rate === "30M");
  if (rank30) return rank30;
  return [...list].sort((a, b) => (b.viewer_count || 0) - (a.viewer_count || 0))[0] || list[0];
}

function makeEmptyCache(p: PlatformType): PlatformDiscoverCache {
  const defId = defaultCatId(p);
  return {
    initialized: false,
    groups: [],
    activeGroupId: "hot",
    selectedCatId: defId,
    selectedCatName: "全部热门",
    displayCatId: defId,
    displayCatName: "全部热门",
    spotlightRoom: null,
    roomsByCat: {},
    rooms: [],
    page: 1,
    totalPages: 1,
  };
}

const store = useAppStore();
const scrollRegionRef = ref<HTMLElement | null>(null);
const groupTabTrackRef = ref<HTMLElement | null>(null);
const subCatTrackRef = ref<HTMLElement | null>(null);
const homeSlideDir = ref<"velo-slide-left" | "velo-slide-right">("velo-slide-left");
const platformSlideDir = ref<"velo-slide-left" | "velo-slide-right">("velo-slide-left");
const categorySlideDir = ref<"velo-cat-left" | "velo-cat-right">("velo-cat-left");
const groupTabInd = useSlidingIndicator(groupTabTrackRef, {
  activeSelector: '[aria-selected="true"]',
  mode: "underline",
  insetX: 2,
});
const subCatInd = useSlidingIndicator(subCatTrackRef, {
  activeSelector: '[aria-pressed="true"]',
  mode: "pill",
});
const heartAnimState = ref<Record<string, "like" | "unlike">>({});
const heartAnimTimers = new Map<string, number>();

const PLATFORM_ORDER: Record<PlatformType, number> = {
  huya: 0,
  douyu: 1,
  bilibili: 2,
};
const savedScrollByTab: Record<"favorites" | "discover", number> = {
  favorites: 0,
  discover: 0,
};

const addInput = ref("");
const addPlatform = ref<PlatformType>(store.config.default_platform || "huya");
const favPlatformFilter = ref<"all" | PlatformType>("all");
const filterMode = ref<"all" | "live" | "offline">("all");

const homeTab = computed(() => store.homeTab);
const discoverPlatform = computed(() => store.discoverPlatform);

const platformCaches = ref<Record<PlatformType, PlatformDiscoverCache>>({
  huya: makeEmptyCache("huya"),
  douyu: makeEmptyCache("douyu"),
  bilibili: makeEmptyCache("bilibili"),
});
const discoverLoading = ref(false);
const categoryLoading = ref(false);
const discoverLoadingMore = ref(false);
const discoverError = ref("");
const expandSubCats = ref(false);
let fetchTicket = 0;

const curCache = computed(() => platformCaches.value[discoverPlatform.value]);

const activeGroup = computed(
  () =>
    curCache.value.groups.find((g) => g.id === curCache.value.activeGroupId) ||
    curCache.value.groups[0] ||
    null
);

const visibleSubCats = computed(() => {
  const items = activeGroup.value?.items || [];
  if (expandSubCats.value || items.length <= 14) return items;
  return items.slice(0, 14);
});

const hiddenSubCatCount = computed(() => {
  const total = activeGroup.value?.items.length || 0;
  return total > 14 ? total - 14 : 0;
});

const activeEngineShort = computed(() => {
  return ENGINE_OPTIONS.find((e) => e.id === store.config.engine.engine)?.short || "DRBA 120";
});

// 焦点主推：稳定锚定在当前平台，切分区时不闪烁、不销毁、不引起整页跳动
const spotlightRoom = computed<DiscoverRoom | null>(() => {
  return curCache.value.spotlightRoom || pickSpotlightRoom(curCache.value.rooms);
});

const favoriteKeySet = computed(
  () => new Set(store.favorites.map((f) => `${f.platform || "huya"}:${f.room_id}`))
);

const platformFilteredFavorites = computed(() => {
  if (favPlatformFilter.value === "all") return store.favorites;
  return store.favorites.filter((f) => (f.platform || "huya") === favPlatformFilter.value);
});

const liveCount = computed(
  () => platformFilteredFavorites.value.filter((f) => f.live_info?.is_live).length
);

const offlineCount = computed(
  () => platformFilteredFavorites.value.filter((f) => !f.live_info?.is_live).length
);

function sortFavs(list: FavoriteRoom[]): FavoriteRoom[] {
  return [...list].sort((a, b) => {
    const al = a.live_info?.is_live ? 1 : 0;
    const bl = b.live_info?.is_live ? 1 : 0;
    if (al !== bl) return bl - al;
    return (b.live_info?.viewer_count || 0) - (a.live_info?.viewer_count || 0);
  });
}

const liveFavorites = computed(() =>
  sortFavs(platformFilteredFavorites.value.filter((f) => f.live_info?.is_live))
);

const offlineFavorites = computed(() =>
  sortFavs(platformFilteredFavorites.value.filter((f) => !f.live_info?.is_live))
);

const visibleFavorites = computed(() => {
  if (filterMode.value === "live") return liveFavorites.value;
  if (filterMode.value === "offline") return offlineFavorites.value;
  return sortFavs(platformFilteredFavorites.value);
});

const showGroupedFavorites = computed(
  () =>
    filterMode.value === "all" &&
    liveFavorites.value.length > 0 &&
    offlineFavorites.value.length > 0
);

function onHomeScroll() {
  if (store.activePage !== "home" || !scrollRegionRef.value) return;
  savedScrollByTab[homeTab.value] = scrollRegionRef.value.scrollTop;
}

function restoreHomeScroll(tab: "favorites" | "discover" = homeTab.value) {
  const target = savedScrollByTab[tab] || 0;
  nextTick(() => {
    if (scrollRegionRef.value) {
      scrollRegionRef.value.scrollTop = target;
    }
    window.requestAnimationFrame(() => {
      if (scrollRegionRef.value) {
        scrollRegionRef.value.scrollTop = target;
      }
    });
  });
}

watch(
  () => store.activePage,
  (next, prev) => {
    if (next === "home" && prev !== "home") {
      restoreHomeScroll(homeTab.value);
    }
  }
);

watch(
  () => store.homeTab,
  async (next, prev) => {
    if (prev && scrollRegionRef.value) {
      savedScrollByTab[prev] = scrollRegionRef.value.scrollTop;
    }
    if (next !== prev) {
      homeSlideDir.value = next === "discover" ? "velo-slide-left" : "velo-slide-right";
    }
    restoreHomeScroll(next);
    if (next === "discover") {
      const c = platformCaches.value[discoverPlatform.value];
      if (!c.initialized) {
        await loadPlatformDiscover(discoverPlatform.value, false);
      }
    }
  }
);

watch(
  () => store.discoverPlatform,
  async (next, prev) => {
    const prevIdx = PLATFORM_ORDER[prev] ?? 0;
    const nextIdx = PLATFORM_ORDER[next] ?? 0;
    if (nextIdx !== prevIdx) {
      platformSlideDir.value = nextIdx > prevIdx ? "velo-slide-left" : "velo-slide-right";
    }
    expandSubCats.value = false;
    discoverError.value = "";
    if (homeTab.value === "discover" && !platformCaches.value[next].initialized) {
      await loadPlatformDiscover(next, false);
    }
  }
);

watch(
  () => store.enabledDiscoverPlatforms,
  (list) => {
    if (!list.length) return;
    if (!list.some((p) => p.id === discoverPlatform.value)) {
      store.discoverPlatform = list[0].id;
    }
  },
  { deep: true }
);

watch(
  () => [
    curCache.value.activeGroupId,
    curCache.value.groups.length,
    discoverPlatform.value,
    homeTab.value,
  ],
  () => {
    groupTabInd.update();
  },
  { flush: "post" }
);

watch(
  () => [
    curCache.value.selectedCatId,
    curCache.value.activeGroupId,
    expandSubCats.value,
    visibleSubCats.value.length,
    discoverPlatform.value,
    homeTab.value,
  ],
  () => {
    subCatInd.update();
  },
  { flush: "post" }
);

watch(
  () => store.leftRailCollapsed,
  () => {
    window.setTimeout(() => {
      groupTabInd.update();
      subCatInd.update();
    }, 260);
  }
);

onMounted(() => {
  if (homeTab.value === "discover") {
    const c = platformCaches.value[discoverPlatform.value];
    if (!c.initialized) {
      loadPlatformDiscover(discoverPlatform.value, false);
    }
  } else if (
    store.config.auto_refresh_favorites !== false &&
    store.favorites.length &&
    !store.favoritesLoading
  ) {
    store.refreshFavorites();
  }
});

onUnmounted(() => {
  for (const t of heartAnimTimers.values()) {
    window.clearTimeout(t);
  }
  heartAnimTimers.clear();
});

async function loadPlatformDiscover(p: PlatformType, force = false) {
  const ticket = ++fetchTicket;
  const c = platformCaches.value[p];
  const hasExisting = c.rooms.length > 0;
  if (hasExisting) {
    categoryLoading.value = true;
  } else {
    discoverLoading.value = true;
  }
  discoverError.value = "";
  try {
    if (!c.groups.length || force) {
      const groups = await api.getDiscoverCategories(p, force);
      if (ticket !== fetchTicket) return;
      c.groups = groups;
      if (!groups.some((g) => g.id === c.activeGroupId) && groups.length) {
        c.activeGroupId = groups[0].id;
      }
    }
    const pageData = await api.getDiscoverRooms(p, c.selectedCatId, 1, force);
    if (ticket !== fetchTicket) return;
    c.roomsByCat[c.selectedCatId] = {
      rooms: pageData.rooms,
      page: pageData.page,
      totalPages: pageData.total_pages,
      fetchedAt: Date.now(),
    };
    c.rooms = pageData.rooms;
    c.page = pageData.page;
    c.totalPages = pageData.total_pages;
    c.displayCatId = c.selectedCatId;
    c.displayCatName = c.selectedCatName;
    if (!c.spotlightRoom || force || c.selectedCatId === defaultCatId(p)) {
      c.spotlightRoom = pickSpotlightRoom(pageData.rooms) || c.spotlightRoom;
    }
    c.initialized = true;
    store.discoverRoomCounts[p] = pageData.rooms.length;
  } catch (err) {
    if (ticket !== fetchTicket) return;
    discoverError.value = err instanceof Error ? err.message : String(err);
  } finally {
    if (ticket === fetchTicket) {
      discoverLoading.value = false;
      categoryLoading.value = false;
    }
  }
}

function selectParentGroup(groupId: string, ev?: MouseEvent) {
  if (curCache.value.activeGroupId === groupId) return;
  curCache.value.activeGroupId = groupId;
  expandSubCats.value = false;
  if (ev?.currentTarget instanceof HTMLElement) {
    ev.currentTarget.scrollIntoView({ behavior: "smooth", block: "nearest", inline: "nearest" });
  }
}

function computeCatSlideDir(oldCatId: string, newCatId: string): "velo-cat-left" | "velo-cat-right" {
  const items = activeGroup.value?.items || [];
  const oldIdx = items.findIndex((i) => i.id === oldCatId);
  const newIdx = items.findIndex((i) => i.id === newCatId);
  if (oldIdx !== -1 && newIdx !== -1 && oldIdx !== newIdx) {
    return newIdx > oldIdx ? "velo-cat-left" : "velo-cat-right";
  }
  return "velo-cat-left";
}

async function selectCategory(catId: string, name: string) {
  const p = discoverPlatform.value;
  const c = platformCaches.value[p];
  if (c.selectedCatId === catId && c.displayCatId === catId && c.rooms.length && !discoverError.value) {
    return;
  }
  const prevCatId = c.displayCatId || c.selectedCatId;
  categorySlideDir.value = computeCatSlideDir(prevCatId, catId);
  c.selectedCatId = catId;
  c.selectedCatName = name;
  discoverError.value = "";

  // 命中 60s 分区缓存：0ms 零刷新顺滑切换
  const cached = c.roomsByCat[catId];
  if (cached && Date.now() - cached.fetchedAt < CAT_CACHE_TTL_MS) {
    ++fetchTicket;
    categoryLoading.value = false;
    discoverLoading.value = false;
    c.rooms = cached.rooms;
    c.page = cached.page;
    c.totalPages = cached.totalPages;
    c.displayCatId = catId;
    c.displayCatName = name;
    return;
  }

  const ticket = ++fetchTicket;
  // 保留当前网格与顶部焦点大卡，不切骨架屏、不刷新整页
  if (c.rooms.length > 0) {
    categoryLoading.value = true;
  } else {
    discoverLoading.value = true;
  }

  try {
    const pageData = await api.getDiscoverRooms(p, catId, 1, false);
    if (ticket !== fetchTicket) return;
    c.roomsByCat[catId] = {
      rooms: pageData.rooms,
      page: pageData.page,
      totalPages: pageData.total_pages,
      fetchedAt: Date.now(),
    };
    c.rooms = pageData.rooms;
    c.page = pageData.page;
    c.totalPages = pageData.total_pages;
    c.displayCatId = catId;
    c.displayCatName = name;
    if (!c.spotlightRoom && pageData.rooms.length) {
      c.spotlightRoom = pickSpotlightRoom(pageData.rooms);
    }
    store.discoverRoomCounts[p] = pageData.rooms.length;
  } catch (err) {
    if (ticket !== fetchTicket) return;
    discoverError.value = err instanceof Error ? err.message : String(err);
  } finally {
    if (ticket === fetchTicket) {
      discoverLoading.value = false;
      categoryLoading.value = false;
    }
  }
}

async function loadMoreRooms() {
  const p = discoverPlatform.value;
  const c = platformCaches.value[p];
  if (discoverLoadingMore.value || c.page >= c.totalPages) return;
  discoverLoadingMore.value = true;
  try {
    const nextPage = c.page + 1;
    const pageData = await api.getDiscoverRooms(p, c.selectedCatId, nextPage, false);
    const existing = new Set(c.rooms.map((r) => r.room_id));
    for (const room of pageData.rooms) {
      if (!existing.has(room.room_id)) {
        c.rooms.push(room);
      }
    }
    c.page = pageData.page;
    c.totalPages = pageData.total_pages;
    c.roomsByCat[c.selectedCatId] = {
      rooms: c.rooms,
      page: c.page,
      totalPages: c.totalPages,
      fetchedAt: Date.now(),
    };
    store.discoverRoomCounts[p] = c.rooms.length;
  } catch (err) {
    store.showToast(err instanceof Error ? err.message : String(err));
  } finally {
    discoverLoadingMore.value = false;
  }
}

function onAddInput() {
  const detected = detectPlatformFromInput(addInput.value, addPlatform.value);
  if (detected !== addPlatform.value) {
    addPlatform.value = detected;
  }
}

async function addFavorite() {
  const cleaned = addInput.value.trim();
  if (!cleaned) return;
  const plat = detectPlatformFromInput(cleaned, addPlatform.value);
  addPlatform.value = plat;
  await store.addFavoriteById(cleaned, plat);
  addInput.value = "";
}

function isRoomFavorited(room: DiscoverRoom): boolean {
  return favoriteKeySet.value.has(`${room.platform}:${room.room_id}`);
}

function getHeartAnim(room: DiscoverRoom): "like" | "unlike" | undefined {
  return heartAnimState.value[`${room.platform}:${room.room_id}`];
}

function toggleDiscoverFavorite(room: DiscoverRoom) {
  const key = `${room.platform}:${room.room_id}`;
  const willLike = !isRoomFavorited(room);
  const prevTimer = heartAnimTimers.get(key);
  if (prevTimer) window.clearTimeout(prevTimer);
  delete heartAnimState.value[key];
  window.requestAnimationFrame(() => {
    heartAnimState.value[key] = willLike ? "like" : "unlike";
  });
  heartAnimTimers.set(
    key,
    window.setTimeout(() => {
      delete heartAnimState.value[key];
      heartAnimTimers.delete(key);
    }, 560)
  );
  store.toggleFavoriteRoom({
    platform: room.platform,
    room_id: room.room_id,
    alias: room.title,
    streamer: room.streamer,
    avatar: room.avatar,
  });
}

function openFavoriteRoom(fav: FavoriteRoom) {
  store.openRoom(fav.room_id, undefined, fav.platform, {
    streamer: fav.live_info?.streamer || fav.streamer || fav.room_id,
    title: fav.live_info?.title || fav.alias || "",
    avatar: fav.live_info?.avatar || fav.avatar || "",
    cover: fav.live_info?.cover || "",
    category: fav.live_info?.category || "",
    is_live: Boolean(fav.live_info?.is_live),
    viewer_count: fav.live_info?.viewer_count || 0,
  });
}

function openSearchResult(item: {
  platform: PlatformType;
  room_id: string;
  streamer: string;
  title: string;
  avatar: string;
  cover: string;
  category: string;
  is_live: boolean;
  viewer_count: number;
}) {
  store.closeSearchPanel();
  store.openRoom(item.room_id, undefined, item.platform, {
    streamer: item.streamer,
    title: item.title,
    avatar: item.avatar,
    cover: item.cover,
    category: item.category,
    is_live: item.is_live,
    viewer_count: item.viewer_count,
  });
}

function getSearchHeartAnim(item: { platform: PlatformType; room_id: string }): "like" | "unlike" | undefined {
  return heartAnimState.value[`${item.platform}:${item.room_id}`];
}

function toggleSearchFavorite(item: {
  platform: PlatformType;
  room_id: string;
  title: string;
  streamer: string;
  avatar: string;
}) {
  const key = `${item.platform}:${item.room_id}`;
  const willLike = !favoriteKeySet.value.has(key);
  const prevTimer = heartAnimTimers.get(key);
  if (prevTimer) window.clearTimeout(prevTimer);
  delete heartAnimState.value[key];
  window.requestAnimationFrame(() => {
    heartAnimState.value[key] = willLike ? "like" : "unlike";
  });
  heartAnimTimers.set(
    key,
    window.setTimeout(() => {
      delete heartAnimState.value[key];
      heartAnimTimers.delete(key);
    }, 560)
  );
  store.toggleFavoriteRoom({
    platform: item.platform,
    room_id: item.room_id,
    alias: item.title,
    streamer: item.streamer,
    avatar: item.avatar,
  });
}

function platformShort(p?: PlatformType | string): string {
  const key = (p || "huya") as PlatformType;
  return PLATFORM_META[key]?.short || "虎牙";
}

function formatViewers(n?: number): string {
  if (!n || n <= 0) return "";
  if (n >= 10000) return `${(n / 10000).toFixed(1)}万`;
  return String(n);
}
</script>

<template>
  <div class="theme-surface flex-1 flex flex-col overflow-hidden bg-[var(--bg-canvas)]">
    <div
      ref="scrollRegionRef"
      class="velo-scroll-region flex-1 overflow-y-auto px-7 py-5"
      @scroll.passive="onHomeScroll"
    >
      <div class="max-w-[1380px] mx-auto">
        <div class="overflow-x-clip">
          <!-- ==================== 搜索主播结果画廊 ==================== -->
          <div v-if="store.searchPanelOpen" class="space-y-5">
            <header class="flex flex-wrap items-center justify-between gap-3 pb-3.5 border-b border-[var(--border-subtle)]">
              <div class="flex items-center gap-3 min-w-0">
                <div class="w-9 h-9 rounded-xl bg-[var(--accent-soft)] text-[var(--accent-text)] flex items-center justify-center shrink-0">
                  <Search class="w-4 h-4" />
                </div>
                <div class="min-w-0">
                  <div class="flex items-center gap-2 flex-wrap">
                    <h1 class="font-display text-[19px] font-bold text-[var(--text-primary)] m-0 truncate">
                      搜索「{{ store.searchKeyword }}」
                    </h1>
                    <span class="text-[12px] text-[var(--text-muted)] tabular-nums">
                      <template v-if="store.searchLoading">正在检索中…</template>
                      <template v-else>共找到 {{ store.searchResults.length }} 个相关直播间</template>
                    </span>
                  </div>
                  <p class="text-[11.5px] text-[var(--text-muted)] m-0 mt-0.5">
                    优先展示正在开播的直播间，支持单平台精准搜索或三平台一键同搜
                  </p>
                </div>
              </div>

              <div class="flex items-center gap-2 flex-wrap">
                <button
                  type="button"
                  class="velo-press h-8 px-3 rounded-full bg-[var(--bg-surface)] hover:bg-[var(--bg-hover)] border border-[var(--border-subtle)] text-[12px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] inline-flex items-center gap-1.5 cursor-pointer transition-colors"
                  @click="
                    store.closeSearchPanel();
                    store.openRoom(
                      store.searchKeyword,
                      undefined,
                      store.searchScope === 'all' ? store.discoverPlatform : store.searchScope
                    );
                  "
                >
                  <ArrowUpRight class="w-3.5 h-3.5" />
                  <span>直接当作房间号进入</span>
                </button>
                <button
                  type="button"
                  class="velo-press h-8 px-3.5 rounded-full bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-hover)] text-[12px] font-medium text-[var(--text-primary)] inline-flex items-center gap-1.5 cursor-pointer transition-colors"
                  @click="store.closeSearchPanel()"
                >
                  <X class="w-3.5 h-3.5" />
                  <span>返回浏览</span>
                </button>
              </div>
            </header>

            <!-- 平台范围筛选胶囊 -->
            <div class="flex items-center gap-2 flex-wrap">
              <button
                type="button"
                class="h-8 px-3.5 rounded-full text-[12px] font-medium transition-all cursor-pointer border"
                :class="
                  store.searchScope === 'all'
                    ? 'bg-[var(--accent)] border-transparent text-[var(--accent-fg)] font-semibold'
                    : 'bg-[var(--bg-surface)] border-[var(--border-subtle)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                "
                @click="store.runStreamerSearch(store.searchKeyword, 'all')"
              >
                全平台三端同搜
              </button>
              <button
                v-for="p in PLATFORM_LIST"
                :key="`search-scope-${p.id}`"
                type="button"
                class="h-8 px-3.5 rounded-full text-[12px] font-medium inline-flex items-center gap-1.5 transition-all cursor-pointer border"
                :class="
                  store.searchScope === p.id
                    ? 'bg-[var(--accent)] border-transparent text-[var(--accent-fg)] font-semibold'
                    : 'bg-[var(--bg-surface)] border-[var(--border-subtle)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                "
                @click="store.runStreamerSearch(store.searchKeyword, p.id)"
              >
                <PlatformIcon :platform="p.id" :size="14" />
                <span>{{ p.name }}</span>
              </button>
            </div>

            <!-- 加载中 -->
            <div v-if="store.searchLoading" class="py-16 flex flex-col items-center gap-2.5 text-[var(--text-muted)]">
              <Loader2 class="w-6 h-6 animate-spin text-[var(--accent)]" />
              <span class="text-[12.5px]">正在搜索相关主播与直播间…</span>
            </div>

            <!-- 报错 -->
            <div
              v-else-if="store.searchError"
              class="p-6 rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-center space-y-2"
            >
              <p class="text-[13px] text-[var(--text-primary)] m-0">搜索请求失败：{{ store.searchError }}</p>
              <button
                type="button"
                class="h-8 px-4 rounded-full bg-[var(--accent)] text-[var(--accent-fg)] text-xs font-semibold cursor-pointer"
                @click="store.runStreamerSearch(store.searchKeyword, store.searchScope)"
              >
                重试搜索
              </button>
            </div>

            <!-- 空结果 -->
            <div
              v-else-if="!store.searchResults.length"
              class="p-10 rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-center space-y-2.5"
            >
              <p class="text-[14px] font-semibold text-[var(--text-primary)] m-0">
                未在当前范围找到「{{ store.searchKeyword }}」相关主播
              </p>
              <p class="text-[12px] text-[var(--text-muted)] m-0">
                可以点击上方「全平台三端同搜」扩大范围，或直接输入房间号直达。
              </p>
            </div>

            <!-- 结果卡片网格 -->
            <div v-else class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-3.5">
              <div
                v-for="item in store.searchResults"
                :key="`${item.platform}:${item.room_id}`"
                class="group rounded-[15px] bg-[var(--bg-surface)] border border-[var(--border-subtle)] hover:border-[var(--accent-border)] p-3.5 flex flex-col gap-3 transition-all duration-200 hover:-translate-y-0.5 cursor-pointer"
                style="box-shadow: var(--card-shadow);"
                @click="openSearchResult(item)"
              >
                <div class="flex items-start gap-3 min-w-0">
                  <div class="relative shrink-0">
                    <img
                      v-if="item.avatar || item.cover"
                      :src="item.avatar || item.cover"
                      alt=""
                      class="w-11 h-11 rounded-full object-cover bg-[var(--bg-surface-alt)] ring-1 ring-[var(--border-subtle)]"
                      referrerpolicy="no-referrer"
                    />
                    <div
                      v-else
                      class="w-11 h-11 rounded-full bg-[var(--accent-soft)] text-[var(--accent-text)] font-bold text-sm flex items-center justify-center"
                    >
                      {{ item.streamer.slice(0, 1) }}
                    </div>
                    <span
                      class="absolute -bottom-0.5 -right-0.5 w-3 h-3 rounded-full ring-2 ring-[var(--bg-surface)]"
                      :class="item.is_live ? 'bg-emerald-500' : 'bg-rose-500/80'"
                      :title="item.is_live ? '正在直播' : '暂未开播'"
                    />
                  </div>

                  <div class="min-w-0 flex-1">
                    <div class="flex items-center gap-1.5 min-w-0">
                      <span class="text-[13.5px] font-bold text-[var(--text-primary)] truncate">
                        {{ item.streamer }}
                      </span>
                      <PlatformIcon :platform="item.platform" :size="13" class="shrink-0" />
                    </div>
                    <p
                      class="text-[12px] text-[var(--text-secondary)] truncate m-0 mt-0.5"
                      :title="item.title"
                    >
                      {{ item.title || (item.is_live ? "正在直播中" : "暂未开播") }}
                    </p>
                    <div class="flex items-center gap-2 mt-1.5 text-[11px] text-[var(--text-muted)]">
                      <span
                        class="px-1.5 py-[1px] rounded-md font-medium"
                        :class="
                          item.is_live
                            ? 'bg-emerald-500/12 text-emerald-500'
                            : 'bg-rose-500/12 text-rose-500'
                        "
                      >
                        {{ item.is_live ? "直播中" : "未开播" }}
                      </span>
                      <span class="font-mono-tech">#{{ item.room_id }}</span>
                      <span v-if="item.viewer_count > 0" class="inline-flex items-center gap-0.5 tabular-nums ml-auto">
                        <Eye class="w-3 h-3" />
                        {{ formatViewers(item.viewer_count) }}
                      </span>
                    </div>
                  </div>
                </div>

                <div class="flex items-center justify-between pt-2 border-t border-[var(--border-subtle)]/70">
                  <span class="text-[11px] text-[var(--text-muted)] truncate">
                    {{ item.category || PLATFORM_META[item.platform]?.name }}
                  </span>
                  <div class="flex items-center gap-1.5 shrink-0">
                    <button
                      type="button"
                      :aria-pressed="favoriteKeySet.has(`${item.platform}:${item.room_id}`)"
                      class="velo-press relative h-6 px-2.5 rounded-full text-[11px] font-medium inline-flex items-center gap-1 transition-all cursor-pointer"
                      :class="
                        favoriteKeySet.has(`${item.platform}:${item.room_id}`)
                          ? 'bg-[var(--heart-soft)] text-[var(--heart)]'
                          : 'bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] hover:text-[var(--heart)]'
                      "
                      @click.stop="toggleSearchFavorite(item)"
                    >
                      <span v-if="getSearchHeartAnim(item) === 'like'" class="velo-fav-heart-ring" />
                      <svg
                        viewBox="0 0 24 24"
                        width="12"
                        height="12"
                        aria-hidden="true"
                        class="relative z-10 text-[var(--heart)] transition-transform duration-200"
                        :class="{
                          'velo-fav-heart-like': getSearchHeartAnim(item) === 'like',
                          'velo-fav-heart-unlike': getSearchHeartAnim(item) === 'unlike',
                        }"
                      >
                        <path
                          d="M12 20.6C11.68 20.6 11.37 20.49 11.12 20.28C9.04 18.54 3 13.78 3 8.82C3 5.82 5.34 3.5 8.26 3.5C9.88 3.5 11.36 4.24 12 5.42C12.64 4.24 14.12 3.5 15.74 3.5C18.66 3.5 21 5.82 21 8.82C21 13.78 14.96 18.54 12.88 20.28C12.63 20.49 12.32 20.6 12 20.6Z"
                          :fill="favoriteKeySet.has(`${item.platform}:${item.room_id}`) ? 'currentColor' : 'none'"
                          stroke="currentColor"
                          stroke-width="2.1"
                          stroke-linecap="round"
                          stroke-linejoin="round"
                        />
                      </svg>
                      <span>{{ favoriteKeySet.has(`${item.platform}:${item.room_id}`) ? "已关注" : "关注" }}</span>
                    </button>
                    <span class="h-6 px-2.5 rounded-full bg-[var(--accent-soft)] group-hover:bg-[var(--accent)] text-[var(--accent-text)] group-hover:text-[var(--accent-fg)] text-[11px] font-semibold inline-flex items-center gap-1 transition-colors">
                      <Play class="w-2.5 h-2.5 fill-current" />
                      <span>进入</span>
                    </span>
                  </div>
                </div>
              </div>
            </div>
          </div>

          <Transition v-else :name="homeSlideDir" mode="out-in">
            <!-- ==================== 视图 1：我的关注 ==================== -->
            <div v-if="homeTab === 'favorites'" key="favorites" class="space-y-6">
              <!-- 顶部画报风标题 + 快速添加关注与刷新 -->
              <header class="flex flex-wrap items-end justify-between gap-4">
                <div>
                  <p class="font-serif-editorial text-[11px] tracking-[0.1em] uppercase text-[var(--accent-text)] m-0 mb-1">
                    PERSONAL CURATION
                  </p>
                  <div class="flex items-baseline gap-3">
                    <h1 class="font-display text-[23px] font-bold tracking-[-0.02em] text-[var(--text-primary)] m-0">
                      我的关注
                    </h1>
                    <span class="text-[12.5px] text-[var(--text-secondary)] tabular-nums">
                      {{ liveCount }} 位正在直播 · 共 {{ store.favorites.length }} 位关注
                    </span>
                  </div>
                </div>

                <div class="flex items-center gap-2">
                  <form
                    class="flex items-center h-9 rounded-full bg-[var(--bg-surface)] border border-[var(--border-subtle)] focus-within:border-[var(--accent-border)] transition-colors overflow-hidden pl-1 pr-1"
                    style="box-shadow: var(--card-shadow);"
                    @submit.prevent="addFavorite"
                  >
                    <select
                      v-model="addPlatform"
                      aria-label="选择关注平台"
                      class="velo-select h-7 pl-2.5 pr-1 bg-transparent text-[11.5px] font-medium text-[var(--text-secondary)] border-r border-[var(--border-subtle)] focus:outline-none cursor-pointer"
                    >
                      <option v-for="p in PLATFORM_LIST" :key="p.id" :value="p.id">{{ p.short }}</option>
                    </select>
                    <input
                      v-model="addInput"
                      type="text"
                      placeholder="房间号或链接..."
                      class="h-full w-36 px-2.5 bg-transparent text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none"
                      @input="onAddInput"
                    />
                    <button
                      type="submit"
                      title="加入关注"
                      class="velo-press h-7 px-3 rounded-full bg-[var(--accent-soft)] hover:bg-[var(--accent)] text-[var(--accent-text)] hover:text-[var(--accent-fg)] text-[11.5px] font-semibold flex items-center gap-1 transition-colors cursor-pointer"
                    >
                      <Plus class="w-3.5 h-3.5" />
                      <span>关注</span>
                    </button>
                  </form>

                  <button
                    type="button"
                    :disabled="store.favoritesLoading"
                    title="刷新开播状态"
                    aria-label="刷新开播状态"
                    class="velo-press h-9 w-9 rounded-full bg-[var(--bg-surface)] hover:bg-[var(--bg-surface-alt)] border border-[var(--border-subtle)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center transition-all cursor-pointer disabled:opacity-50"
                    style="box-shadow: var(--card-shadow);"
                    @click="store.refreshFavorites()"
                  >
                    <RefreshCw class="w-3.5 h-3.5" :class="store.favoritesLoading ? 'animate-spin' : ''" />
                  </button>
                </div>
              </header>

              <!-- 筛选条：全部 / 直播中 / 未开播（保留小红点）+ 平台过滤 -->
              <div
                v-if="store.favorites.length > 0"
                class="flex flex-wrap items-center justify-between gap-3"
              >
                <div
                  class="velo-seg-track velo-seg-filter inline-flex items-center p-[3px] rounded-full bg-[var(--nav-track)] border border-[var(--border-subtle)] text-[12px]"
                >
                  <button
                    type="button"
                    :aria-pressed="filterMode === 'all'"
                    class="velo-seg-btn px-3.5 h-[27px] rounded-full font-medium transition-colors cursor-pointer"
                    :class="
                      filterMode === 'all'
                        ? 'text-[var(--text-primary)]'
                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    "
                    @click="filterMode = 'all'"
                  >
                    全部 <span class="ml-1 text-[10.5px] opacity-65 tabular-nums">{{ platformFilteredFavorites.length }}</span>
                  </button>
                  <button
                    type="button"
                    :aria-pressed="filterMode === 'live'"
                    class="velo-seg-btn px-3.5 h-[27px] rounded-full font-medium flex items-center gap-1.5 transition-colors cursor-pointer"
                    :class="
                      filterMode === 'live'
                        ? 'text-[var(--text-primary)]'
                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    "
                    @click="filterMode = 'live'"
                  >
                    <span class="w-1.5 h-1.5 rounded-full bg-[var(--live-green)]" />
                    <span>直播中</span>
                    <span class="text-[10.5px] opacity-65 tabular-nums">{{ liveCount }}</span>
                  </button>
                  <button
                    type="button"
                    :aria-pressed="filterMode === 'offline'"
                    class="velo-seg-btn px-3.5 h-[27px] rounded-full font-medium flex items-center gap-1.5 transition-colors cursor-pointer"
                    :class="
                      filterMode === 'offline'
                        ? 'text-[var(--text-primary)]'
                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    "
                    @click="filterMode = 'offline'"
                  >
                    <span class="w-1.5 h-1.5 rounded-full bg-red-500" />
                    <span>未开播</span>
                    <span class="text-[10.5px] opacity-65 tabular-nums">{{ offlineCount }}</span>
                  </button>
                </div>

                <div
                  class="velo-seg-track velo-seg-fav-plat inline-flex items-center p-[3px] rounded-full bg-[var(--nav-track)] border border-[var(--border-subtle)] text-[11.5px]"
                >
                  <button
                    type="button"
                    :aria-pressed="favPlatformFilter === 'all'"
                    class="velo-seg-btn px-3 h-[27px] rounded-full font-medium transition-colors cursor-pointer"
                    :class="
                      favPlatformFilter === 'all'
                        ? 'text-[var(--text-primary)]'
                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    "
                    @click="favPlatformFilter = 'all'"
                  >
                    全平台
                  </button>
                  <button
                    v-for="p in PLATFORM_LIST"
                    :key="p.id"
                    type="button"
                    :aria-pressed="favPlatformFilter === p.id"
                    class="velo-seg-btn px-3 h-[27px] rounded-full font-medium flex items-center gap-1.5 transition-colors cursor-pointer"
                    :class="
                      favPlatformFilter === p.id
                        ? 'text-[var(--text-primary)]'
                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    "
                    @click="favPlatformFilter = p.id"
                  >
                    <PlatformIcon :platform="p.id" :size="13" />
                    <span>{{ p.short }}</span>
                  </button>
                </div>
              </div>

              <!-- 方案 B 正在开播 · 横向一键直达头像带 -->
              <section
                v-if="liveFavorites.length > 0 && filterMode !== 'offline'"
                class="p-4 px-5 rounded-[16px] bg-[var(--bg-surface)]"
                style="box-shadow: var(--card-shadow);"
              >
                <div class="flex items-baseline justify-between mb-3.5">
                  <h2 class="text-[13.5px] font-semibold text-[var(--text-primary)] m-0">
                    正在开播 · 一键直达
                  </h2>
                  <span class="text-[11.5px] text-[var(--text-muted)]">点击头像立即开启 120fps 播放</span>
                </div>
                <div class="flex items-start gap-5 overflow-x-auto pb-1">
                  <button
                    v-for="fav in liveFavorites"
                    :key="`strip-${fav.platform}:${fav.room_id}`"
                    type="button"
                    class="group flex flex-col items-center gap-2 w-[78px] shrink-0 cursor-pointer transition-transform hover:-translate-y-0.5"
                    @click="openFavoriteRoom(fav)"
                  >
                    <div class="relative w-[56px] h-[56px] p-[2.5px] rounded-full border-2 border-[var(--accent)] bg-[var(--bg-surface)]">
                      <img
                        v-if="fav.live_info?.avatar || fav.avatar"
                        :src="fav.live_info?.avatar || fav.avatar"
                        alt=""
                        class="w-full h-full rounded-full object-cover"
                        referrerpolicy="no-referrer"
                      />
                      <div
                        v-else
                        class="w-full h-full rounded-full bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] text-sm font-bold flex items-center justify-center"
                      >
                        {{ (fav.live_info?.streamer || fav.room_id).slice(0, 1) }}
                      </div>
                      <span
                        class="absolute -bottom-0.5 -right-0.5 w-[18px] h-[18px] rounded-full bg-[var(--bg-surface)] flex items-center justify-center shadow-sm"
                      >
                        <PlatformIcon :platform="fav.platform" :size="12" />
                      </span>
                    </div>
                    <span class="text-[12px] font-medium text-[var(--text-primary)] group-hover:text-[var(--accent-text)] truncate max-w-full transition-colors">
                      {{ fav.live_info?.streamer || fav.streamer || fav.room_id }}
                    </span>
                  </button>
                </div>
              </section>

              <!-- 空状态 -->
              <div
                v-if="!visibleFavorites.length"
                class="rounded-[18px] border border-dashed border-[var(--border-strong)] bg-[var(--bg-surface)]/70 py-16 px-6 flex flex-col items-center text-center"
              >
                <div class="w-11 h-11 rounded-2xl bg-[var(--accent-soft)] text-[var(--accent-text)] flex items-center justify-center mb-3">
                  <Sparkles class="w-5 h-5" />
                </div>
                <p class="font-display text-[15px] font-semibold text-[var(--text-primary)] mb-1">
                  {{
                    filterMode === "live" && platformFilteredFavorites.length
                      ? "当前暂无已开播的关注直播间"
                      : filterMode === "offline" && platformFilteredFavorites.length
                        ? "当前关注的主播均在直播中"
                        : favPlatformFilter !== "all" && store.favorites.length
                          ? `暂无${platformShort(favPlatformFilter)}关注直播间`
                          : "还没有关注的直播间"
                  }}
                </p>
                <p class="text-[12.5px] text-[var(--text-muted)] max-w-md leading-relaxed mb-5">
                  去直播广场逛逛热门赛事与分区，或在上方粘贴任意 虎牙 / 斗鱼 / B站 房间链接。
                </p>
                <div class="flex flex-wrap items-center justify-center gap-2">
                  <button
                    v-for="p in store.enabledDiscoverPlatforms"
                    :key="p.id"
                    type="button"
                    class="velo-press h-8 px-4 rounded-full bg-[var(--bg-surface)] hover:bg-[var(--bg-surface-alt)] border border-[var(--border-subtle)] text-[var(--text-primary)] text-[12px] font-medium flex items-center gap-1.5 transition-all cursor-pointer"
                    @click="store.navigateToDiscover(p.id)"
                  >
                    <PlatformIcon :platform="p.id" :size="14" />
                    <span>逛逛{{ p.name }}</span>
                  </button>
                </div>
              </div>

              <!-- 分组展示：正在直播 + 暂未开播 -->
              <div v-else-if="showGroupedFavorites" class="space-y-7">
                <section>
                  <div class="flex items-center gap-2 mb-3.5">
                    <span class="w-2 h-2 rounded-full bg-[var(--live-green)]" />
                    <h2 class="font-display text-[14.5px] font-semibold text-[var(--text-primary)] m-0">
                      正在直播
                    </h2>
                    <span class="text-[12px] text-[var(--text-muted)] tabular-nums">{{ liveFavorites.length }}</span>
                  </div>

                  <div class="cinema-gallery">
                    <article
                      v-for="fav in liveFavorites"
                      :key="`${fav.platform}:${fav.room_id}`"
                      class="poster-card group flex flex-col cursor-pointer"
                      @click="openFavoriteRoom(fav)"
                    >
                      <div class="poster-cover-wrap">
                        <img
                          v-if="fav.live_info?.cover"
                          :src="fav.live_info.cover"
                          :alt="fav.live_info.title || fav.room_id"
                          loading="lazy"
                          class="poster-cover"
                          referrerpolicy="no-referrer"
                        />
                        <div
                          v-else
                          class="w-full h-full flex items-center justify-center text-[var(--text-muted)] text-xs font-mono-tech"
                        >
                          {{ platformShort(fav.platform) }} · {{ fav.room_id }}
                        </div>
                        <div class="poster-vignette" />
                        <span
                          v-if="fav.live_info?.viewer_count && fav.live_info.viewer_count > 0"
                          class="poster-viewers"
                        >
                          <Eye class="w-3 h-3 opacity-85" />
                          {{ formatViewers(fav.live_info.viewer_count) }}
                        </span>
                        <button
                          type="button"
                          title="取消关注"
                          aria-label="取消关注"
                          class="poster-trash-btn"
                          @click.stop="store.removeFavoriteById(fav.room_id, fav.platform)"
                        >
                          <Trash2 class="w-3.5 h-3.5" />
                        </button>
                      </div>

                      <div class="poster-meta">
                        <img
                          v-if="fav.live_info?.avatar || fav.avatar"
                          :src="fav.live_info?.avatar || fav.avatar"
                          alt=""
                          loading="lazy"
                          class="poster-avatar"
                          referrerpolicy="no-referrer"
                        />
                        <div
                          v-else
                          class="poster-avatar flex items-center justify-center bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] text-[11px] font-semibold"
                        >
                          {{ (fav.live_info?.streamer || fav.room_id).slice(0, 1) }}
                        </div>
                        <div class="min-w-0 flex-1">
                          <h3 class="poster-title" :title="fav.live_info?.title || fav.alias">
                            {{ fav.live_info?.title || fav.alias || `房间 ${fav.room_id}` }}
                          </h3>
                          <div class="poster-sub">
                            <PlatformIcon :platform="fav.platform" :size="13" class="shrink-0" />
                            <span class="truncate">{{ fav.live_info?.streamer || fav.streamer || platformShort(fav.platform) }}</span>
                            <span v-if="fav.live_info?.category" class="poster-tag">{{ fav.live_info.category }}</span>
                          </div>
                        </div>
                      </div>
                    </article>
                  </div>
                </section>

                <section class="pt-3 border-t border-[var(--border-subtle)]">
                  <div class="flex items-center gap-2 mb-3.5">
                    <span class="w-2 h-2 rounded-full bg-red-500" />
                    <h2 class="font-display text-[14px] font-semibold text-[var(--text-secondary)] m-0">
                      暂未开播
                    </h2>
                    <span class="text-[12px] text-[var(--text-muted)] tabular-nums">{{ offlineFavorites.length }}</span>
                  </div>

                  <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
                    <article
                      v-for="fav in offlineFavorites"
                      :key="`${fav.platform}:${fav.room_id}`"
                      class="group p-3 rounded-[14px] bg-[var(--bg-surface)] border border-[var(--border-subtle)] hover:border-[var(--border-strong)] flex items-center gap-3 cursor-pointer transition-all"
                      style="box-shadow: var(--card-shadow);"
                      @click="openFavoriteRoom(fav)"
                    >
                      <img
                        v-if="fav.live_info?.avatar || fav.avatar"
                        :src="fav.live_info?.avatar || fav.avatar"
                        alt=""
                        class="w-10 h-10 rounded-full object-cover shrink-0 grayscale-[25%]"
                        referrerpolicy="no-referrer"
                      />
                      <div
                        v-else
                        class="w-10 h-10 rounded-full bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] text-xs font-bold flex items-center justify-center shrink-0"
                      >
                        {{ (fav.live_info?.streamer || fav.room_id).slice(0, 1) }}
                      </div>
                      <div class="min-w-0 flex-1">
                        <div class="flex items-center gap-1.5">
                          <span class="w-1.5 h-1.5 rounded-full bg-red-500 shrink-0" />
                          <span class="text-[13px] font-semibold text-[var(--text-primary)] truncate">
                            {{ fav.live_info?.streamer || fav.streamer || `房间 ${fav.room_id}` }}
                          </span>
                          <PlatformIcon :platform="fav.platform" :size="12" class="shrink-0" />
                        </div>
                        <p class="text-[11.5px] text-[var(--text-muted)] truncate m-0 mt-0.5">
                          {{ fav.live_info?.title || fav.alias || `房间 #${fav.room_id}` }}
                        </p>
                      </div>
                      <button
                        type="button"
                        title="取消关注"
                        class="opacity-0 group-hover:opacity-100 p-1.5 rounded-lg hover:bg-[var(--heart-soft)] text-[var(--text-muted)] hover:text-[var(--heart)] transition-all cursor-pointer shrink-0"
                        @click.stop="store.removeFavoriteById(fav.room_id, fav.platform)"
                      >
                        <Trash2 class="w-3.5 h-3.5" />
                      </button>
                    </article>
                  </div>
                </section>
              </div>

              <!-- 单一筛选态 -->
              <div v-else class="cinema-gallery">
                <article
                  v-for="fav in visibleFavorites"
                  :key="`${fav.platform}:${fav.room_id}`"
                  class="poster-card group flex flex-col cursor-pointer"
                  @click="openFavoriteRoom(fav)"
                >
                  <div class="poster-cover-wrap">
                    <img
                      v-if="fav.live_info?.cover"
                      :src="fav.live_info.cover"
                      :alt="fav.live_info.title || fav.room_id"
                      loading="lazy"
                      class="poster-cover"
                      :class="fav.live_info?.is_live ? '' : 'grayscale-[28%] opacity-80'"
                      referrerpolicy="no-referrer"
                    />
                    <div
                      v-else
                      class="w-full h-full flex items-center justify-center text-[var(--text-muted)] text-xs font-mono-tech"
                    >
                      {{ platformShort(fav.platform) }} · {{ fav.room_id }}
                    </div>
                    <div class="poster-vignette" />
                    <span
                      v-if="fav.live_info?.is_live && fav.live_info.viewer_count > 0"
                      class="poster-viewers"
                    >
                      <Eye class="w-3 h-3 opacity-85" />
                      {{ formatViewers(fav.live_info.viewer_count) }}
                    </span>
                    <span
                      v-else-if="!fav.live_info?.is_live"
                      class="poster-viewers"
                    >
                      <span class="w-1.5 h-1.5 rounded-full bg-red-500" />
                      未开播
                    </span>
                    <button
                      type="button"
                      title="取消关注"
                      aria-label="取消关注"
                      class="poster-trash-btn"
                      @click.stop="store.removeFavoriteById(fav.room_id, fav.platform)"
                    >
                      <Trash2 class="w-3.5 h-3.5" />
                    </button>
                  </div>
                  <div class="poster-meta">
                    <img
                      v-if="fav.live_info?.avatar || fav.avatar"
                      :src="fav.live_info?.avatar || fav.avatar"
                      alt=""
                      loading="lazy"
                      class="poster-avatar"
                      referrerpolicy="no-referrer"
                    />
                    <div
                      v-else
                      class="poster-avatar flex items-center justify-center bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] text-[11px] font-semibold"
                    >
                      {{ (fav.live_info?.streamer || fav.room_id).slice(0, 1) }}
                    </div>
                    <div class="min-w-0 flex-1">
                      <h3 class="poster-title">{{ fav.live_info?.title || fav.alias || `房间 ${fav.room_id}` }}</h3>
                      <div class="poster-sub">
                        <PlatformIcon :platform="fav.platform" :size="13" class="shrink-0" />
                        <span class="truncate">{{ fav.live_info?.streamer || fav.streamer || platformShort(fav.platform) }}</span>
                      </div>
                    </div>
                  </div>
                </article>
              </div>
            </div>

            <!-- ==================== 视图 2：直播广场（方案 B 温润画报流） ==================== -->
            <div v-else key="discover">
              <Transition :name="platformSlideDir" mode="out-in">
                <div :key="discoverPlatform" class="space-y-5">
                  <!-- 今日焦点赛事大卡（Featured Cinema Spotlight：锚定平台不随切分区销毁） -->
                  <article
                    v-if="spotlightRoom"
                    class="spotlight-card"
                  >
                    <div
                      class="spotlight-media"
                      @click="store.openRoom(spotlightRoom.room_id, undefined, spotlightRoom.platform)"
                    >
                      <img
                        v-if="spotlightRoom.cover"
                        :src="spotlightRoom.cover"
                        :alt="spotlightRoom.title"
                        referrerpolicy="no-referrer"
                      />
                      <div class="spotlight-media-scrim" />
                      <div class="spotlight-media-badges">
                        <span class="spotlight-live-chip">
                          <span class="w-1.5 h-1.5 rounded-full bg-[var(--accent)]" />
                          <span>今日焦点 · {{ formatViewers(spotlightRoom.viewer_count) || "热门" }} 正在观看</span>
                        </span>
                      </div>
                    </div>

                    <div class="spotlight-body">
                      <div class="flex items-center flex-wrap gap-2">
                        <span class="font-serif-editorial text-[11px] tracking-[0.09em] uppercase text-[var(--accent-text)]">
                          Featured Cinema
                        </span>
                        <span class="px-2.5 py-0.5 rounded-full bg-[var(--accent-soft)] text-[var(--accent-text)] text-[11px] font-semibold tabular-nums">
                          {{ spotlightRoom.bluray_rate ? `蓝光 ${spotlightRoom.bluray_rate}` : "原画高帧" }}
                        </span>
                        <span class="px-2.5 py-0.5 rounded-full bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] text-[11px] font-medium">
                          {{ activeEngineShort }} AI 补帧
                        </span>
                      </div>

                      <h2
                        class="text-[20px] font-bold leading-[1.32] tracking-[-0.015em] text-[var(--text-primary)] hover:text-[var(--accent-text)] transition-colors cursor-pointer line-clamp-2 m-0"
                        @click="store.openRoom(spotlightRoom.room_id, undefined, spotlightRoom.platform)"
                      >
                        {{ spotlightRoom.title }}
                      </h2>

                      <div class="flex items-center gap-2.5">
                        <img
                          v-if="spotlightRoom.avatar"
                          :src="spotlightRoom.avatar"
                          alt=""
                          class="w-[34px] h-[34px] rounded-full object-cover shrink-0 bg-[var(--bg-surface-alt)]"
                          referrerpolicy="no-referrer"
                        />
                        <div
                          v-else
                          class="w-[34px] h-[34px] rounded-full bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] text-xs font-bold flex items-center justify-center shrink-0"
                        >
                          {{ (spotlightRoom.streamer || spotlightRoom.room_id).slice(0, 1) }}
                        </div>
                        <div class="min-w-0">
                          <div class="flex items-center gap-1.5 text-[13.5px] font-semibold text-[var(--text-primary)]">
                            <span class="truncate">{{ spotlightRoom.streamer || `${platformShort(spotlightRoom.platform)}主播` }}</span>
                            <PlatformIcon :platform="spotlightRoom.platform" :size="13" class="shrink-0" />
                          </div>
                          <div class="text-[11.5px] text-[var(--text-muted)] truncate">
                            {{ PLATFORM_META[spotlightRoom.platform].name }}
                            <template v-if="spotlightRoom.category"> · {{ spotlightRoom.category }}</template>
                            · 房间 #{{ spotlightRoom.room_id }}
                          </div>
                        </div>
                      </div>

                      <div class="flex items-center gap-2.5 pt-0.5">
                        <button
                          type="button"
                          class="velo-press h-9 px-5 rounded-full bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-fg)] text-[13px] font-semibold inline-flex items-center gap-2 transition-colors cursor-pointer"
                          @click="store.openRoom(spotlightRoom.room_id, undefined, spotlightRoom.platform)"
                        >
                          <Play class="w-3.5 h-3.5 fill-current" />
                          <span>进入 120fps 观赛</span>
                        </button>
                        <button
                          type="button"
                          class="velo-press h-9 px-4 rounded-full text-[12.5px] font-medium inline-flex items-center gap-1.5 transition-colors cursor-pointer"
                          :class="
                            isRoomFavorited(spotlightRoom)
                              ? 'bg-[var(--heart-soft)] text-[var(--heart)]'
                              : 'bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] hover:text-[var(--heart)]'
                          "
                          @click="toggleDiscoverFavorite(spotlightRoom)"
                        >
                          <svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true">
                            <path
                              d="M12 20.6C11.68 20.6 11.37 20.49 11.12 20.28C9.04 18.54 3 13.78 3 8.82C3 5.82 5.34 3.5 8.26 3.5C9.88 3.5 11.36 4.24 12 5.42C12.64 4.24 14.12 3.5 15.74 3.5C18.66 3.5 21 5.82 21 8.82C21 13.78 14.96 18.54 12.88 20.28C12.63 20.49 12.32 20.6 12 20.6Z"
                              :fill="isRoomFavorited(spotlightRoom) ? 'currentColor' : 'none'"
                              stroke="currentColor"
                              stroke-width="2"
                              stroke-linecap="round"
                              stroke-linejoin="round"
                            />
                          </svg>
                          <span>{{ isRoomFavorited(spotlightRoom) ? "已关注" : "关注主播" }}</span>
                        </button>
                      </div>
                    </div>
                  </article>

                  <!-- 轻量化画报标题 + 频道大类 + 子分类胶囊（平台切换已归位至左侧 Source List） -->
                  <div class="space-y-3">
                    <div class="relative flex flex-wrap items-center justify-between gap-3 pb-2.5 border-b border-[var(--border-subtle)]">
                      <div class="flex items-center gap-2.5">
                        <PlatformIcon :platform="discoverPlatform" :size="18" />
                        <h2 class="font-display text-[16px] font-bold tracking-[-0.01em] text-[var(--text-primary)] m-0">
                          {{ PLATFORM_META[discoverPlatform].name }} · 精选画报
                        </h2>
                        <span v-if="curCache.rooms.length" class="text-[12px] text-[var(--text-muted)] tabular-nums">
                          {{ curCache.selectedCatName }} · {{ curCache.rooms.length }} 个在播
                        </span>
                        <button
                          type="button"
                          :disabled="discoverLoading || categoryLoading"
                          title="刷新当前分区"
                          class="w-7 h-7 rounded-full hover:bg-[var(--bg-surface-alt)] text-[var(--text-muted)] hover:text-[var(--text-primary)] inline-flex items-center justify-center transition-colors cursor-pointer disabled:opacity-45"
                          @click="loadPlatformDiscover(discoverPlatform, true)"
                        >
                          <RefreshCw class="w-3.5 h-3.5" :class="discoverLoading || categoryLoading ? 'animate-spin' : ''" />
                        </button>
                      </div>

                      <div
                        v-if="curCache.groups.length"
                        ref="groupTabTrackRef"
                        role="tablist"
                        aria-label="直播大类"
                        class="relative flex items-center gap-4 overflow-x-auto pb-1 -mb-1"
                      >
                        <button
                          v-for="grp in curCache.groups"
                          :key="`${discoverPlatform}-${grp.id}`"
                          type="button"
                          role="tab"
                          :aria-selected="curCache.activeGroupId === grp.id"
                          class="relative pb-1 text-[12.5px] whitespace-nowrap transition-colors duration-200 cursor-pointer"
                          :class="
                            curCache.activeGroupId === grp.id
                              ? 'font-semibold text-[var(--accent-text)]'
                              : 'font-medium text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                          "
                          @click="selectParentGroup(grp.id, $event)"
                        >
                          {{ grp.name }}
                        </button>
                        <span
                          class="group-tab-indicator"
                          :class="groupTabInd.ready.value ? 'is-ready' : ''"
                          :style="groupTabInd.style.value"
                          aria-hidden="true"
                        />
                      </div>

                      <!-- 无刷新分区切换时的发丝级暖色流光进度条 -->
                      <div v-if="categoryLoading" class="cat-progress-bar" aria-hidden="true">
                        <span class="cat-progress-runner" />
                      </div>
                    </div>

                    <Transition name="velo-subcat-fade" mode="out-in" @after-enter="subCatInd.update(true)">
                      <div
                        v-if="activeGroup"
                        :key="`${discoverPlatform}-${activeGroup.id}`"
                        ref="subCatTrackRef"
                        class="relative flex flex-wrap items-center gap-2 isolate"
                      >
                        <span
                          class="subcat-pill-indicator"
                          :class="subCatInd.ready.value ? 'is-ready' : ''"
                          :style="subCatInd.style.value"
                          aria-hidden="true"
                        />
                        <button
                          v-for="cat in visibleSubCats"
                          :key="`${discoverPlatform}-${activeGroup.id}-${cat.id}`"
                          type="button"
                          :aria-pressed="curCache.selectedCatId === cat.id"
                          class="velo-press relative z-10 px-3.5 h-[30px] rounded-full text-[12px] transition-colors duration-200 cursor-pointer whitespace-nowrap"
                          :class="
                            curCache.selectedCatId === cat.id
                              ? 'text-[var(--accent-text)] font-semibold'
                              : 'bg-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-surface-alt)] hover:text-[var(--text-primary)] font-medium'
                          "
                          @click="selectCategory(cat.id, cat.name)"
                        >
                          {{ cat.name }}
                        </button>

                        <button
                          v-if="hiddenSubCatCount > 0"
                          type="button"
                          class="relative z-10 px-2.5 h-[30px] rounded-full text-[11.5px] font-medium text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-surface-alt)] inline-flex items-center gap-1 transition-colors cursor-pointer"
                          @click="expandSubCats = !expandSubCats"
                        >
                          <span>{{ expandSubCats ? "收起分区" : `更多 (${hiddenSubCatCount})` }}</span>
                          <ChevronUp v-if="expandSubCats" class="w-3 h-3" />
                          <ChevronDown v-else class="w-3 h-3" />
                        </button>
                      </div>
                    </Transition>
                  </div>

                  <!-- 仅首次完全无数据时展示骨架屏；分区切换绝不清空重建 -->
                  <div v-if="discoverLoading && !curCache.rooms.length" class="cinema-gallery">
                    <div v-for="i in 8" :key="i" class="flex flex-col">
                      <div class="velo-skeleton aspect-video rounded-[14px] bg-[var(--bg-surface-alt)]" />
                      <div class="pt-3 flex items-center gap-2.5">
                        <div class="velo-skeleton w-[30px] h-[30px] rounded-full bg-[var(--bg-surface-alt)] shrink-0" />
                        <div class="flex-1 space-y-1.5">
                          <div class="velo-skeleton h-3.5 w-4/5 rounded bg-[var(--bg-surface-alt)]" />
                          <div class="velo-skeleton h-3 w-1/2 rounded bg-[var(--bg-surface-alt)]" />
                        </div>
                      </div>
                    </div>
                  </div>

                  <!-- 错误态 -->
                  <div
                    v-else-if="discoverError && !curCache.rooms.length"
                    class="rounded-[18px] border border-dashed border-[var(--border-strong)] bg-[var(--bg-surface)]/70 py-16 px-6 flex flex-col items-center text-center gap-3"
                  >
                    <p class="text-[14px] font-semibold text-[var(--text-primary)] m-0">
                      拉取{{ PLATFORM_META[discoverPlatform].name }}列表失败
                    </p>
                    <p class="text-[12px] text-[var(--text-muted)] max-w-md m-0">{{ discoverError }}</p>
                    <button
                      type="button"
                      class="velo-press h-8 px-5 rounded-full bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-fg)] text-[12px] font-semibold cursor-pointer transition-colors"
                      @click="loadPlatformDiscover(discoverPlatform, true)"
                    >
                      重试
                    </button>
                  </div>

                  <!-- 方案 B 宽松无边框 4 列电影画报画廊（分区无刷新横向顺滑过渡） -->
                  <div v-else class="overflow-x-clip">
                    <Transition :name="categorySlideDir" mode="out-in">
                      <div
                        :key="`${discoverPlatform}:${curCache.displayCatId}`"
                        class="transition-opacity duration-200"
                        :class="categoryLoading ? 'opacity-60' : 'opacity-100'"
                      >
                        <div v-if="curCache.rooms.length">
                          <div class="cinema-gallery">
                            <article
                              v-for="room in curCache.rooms"
                              :key="`${room.platform}:${room.room_id}`"
                              class="poster-card group flex flex-col cursor-pointer"
                              @click="store.openRoom(room.room_id, undefined, room.platform)"
                            >
                              <div class="poster-cover-wrap">
                                <img
                                  v-if="room.cover"
                                  :src="room.cover"
                                  :alt="room.title"
                                  loading="lazy"
                                  class="poster-cover"
                                  referrerpolicy="no-referrer"
                                />
                                <div
                                  v-else
                                  class="w-full h-full flex items-center justify-center text-[var(--text-muted)] text-xs font-mono-tech"
                                >
                                  {{ platformShort(room.platform) }} · {{ room.room_id }}
                                </div>
                                <div class="poster-vignette" />

                                <span v-if="room.viewer_count > 0" class="poster-viewers">
                                  <Eye class="w-3 h-3 opacity-85" />
                                  {{ formatViewers(room.viewer_count) }}
                                </span>

                                <span v-if="room.bluray_rate" class="poster-quality">
                                  蓝光 {{ room.bluray_rate }}
                                </span>

                                <button
                                  type="button"
                                  :title="isRoomFavorited(room) ? '取消关注' : '加入我的关注'"
                                  :aria-label="isRoomFavorited(room) ? '取消关注' : '加入我的关注'"
                                  :aria-pressed="isRoomFavorited(room)"
                                  class="poster-heart-btn"
                                  :class="isRoomFavorited(room) ? 'is-fav' : ''"
                                  @click.stop="toggleDiscoverFavorite(room)"
                                >
                                  <span v-if="getHeartAnim(room) === 'like'" class="velo-fav-heart-ring" />
                                  <svg
                                    viewBox="0 0 24 24"
                                    width="14"
                                    height="14"
                                    aria-hidden="true"
                                    class="relative z-10 transition-colors duration-200"
                                    :class="{
                                      'velo-fav-heart-like': getHeartAnim(room) === 'like',
                                      'velo-fav-heart-unlike': getHeartAnim(room) === 'unlike',
                                    }"
                                  >
                                    <path
                                      d="M12 20.6C11.68 20.6 11.37 20.49 11.12 20.28C9.04 18.54 3 13.78 3 8.82C3 5.82 5.34 3.5 8.26 3.5C9.88 3.5 11.36 4.24 12 5.42C12.64 4.24 14.12 3.5 15.74 3.5C18.66 3.5 21 5.82 21 8.82C21 13.78 14.96 18.54 12.88 20.28C12.63 20.49 12.32 20.6 12 20.6Z"
                                      :fill="isRoomFavorited(room) ? 'currentColor' : 'none'"
                                      stroke="currentColor"
                                      stroke-width="2"
                                      stroke-linecap="round"
                                      stroke-linejoin="round"
                                    />
                                  </svg>
                                </button>
                              </div>

                              <div class="poster-meta">
                                <img
                                  v-if="room.avatar"
                                  :src="room.avatar"
                                  alt=""
                                  loading="lazy"
                                  class="poster-avatar"
                                  referrerpolicy="no-referrer"
                                />
                                <div
                                  v-else
                                  class="poster-avatar flex items-center justify-center bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] text-[11px] font-semibold"
                                >
                                  {{ (room.streamer || room.room_id).slice(0, 1) }}
                                </div>
                                <div class="min-w-0 flex-1">
                                  <h3 class="poster-title" :title="room.title">{{ room.title }}</h3>
                                  <div class="poster-sub">
                                    <PlatformIcon :platform="room.platform" :size="13" class="shrink-0" />
                                    <span class="truncate">{{ room.streamer || `${platformShort(room.platform)}主播` }}</span>
                                    <span v-if="room.category" class="poster-tag">{{ room.category }}</span>
                                  </div>
                                </div>
                              </div>
                            </article>
                          </div>

                          <div v-if="curCache.page < curCache.totalPages" class="mt-8 flex justify-center">
                            <button
                              type="button"
                              :disabled="discoverLoadingMore"
                              class="velo-press h-9 px-6 rounded-full bg-[var(--bg-surface)] hover:bg-[var(--bg-surface-alt)] border border-[var(--border-subtle)] text-[12.5px] font-medium text-[var(--text-primary)] flex items-center gap-2 transition-all cursor-pointer disabled:opacity-50"
                              style="box-shadow: var(--card-shadow);"
                              @click="loadMoreRooms"
                            >
                              <Loader2 v-if="discoverLoadingMore" class="w-3.5 h-3.5 animate-spin text-[var(--accent)]" />
                              <span>{{
                                discoverLoadingMore
                                  ? "加载中..."
                                  : `加载更多直播间（第 ${curCache.page}/${curCache.totalPages} 页）`
                              }}</span>
                            </button>
                          </div>
                        </div>

                        <div
                          v-else
                          class="rounded-[18px] border border-dashed border-[var(--border-strong)] bg-[var(--bg-surface)]/70 py-16 px-6 text-center text-[13px] text-[var(--text-muted)]"
                        >
                          当前分区暂无在播直播间，可切换其他分区看看
                        </div>
                      </div>
                    </Transition>
                  </div>
                </div>
              </Transition>
            </div>
          </Transition>
        </div>
      </div>
    </div>

    <!-- 底部极简暖色硬件状态栏 -->
    <footer
      class="theme-surface h-8 shrink-0 bg-[var(--bg-canvas)] border-t border-[var(--border-subtle)] px-7 flex items-center justify-between gap-3 text-[11px] text-[var(--text-muted)] select-none"
    >
      <div class="flex items-center gap-2 min-w-0">
        <span
          class="w-1.5 h-1.5 rounded-full shrink-0"
          :class="store.doctor?.mpv_found ? 'bg-[var(--live-green)]' : 'bg-[var(--accent)]'"
        />
        <span class="truncate">{{ store.doctor?.gpu_name || "正在检测本地硬件..." }}</span>
        <template v-if="store.doctor">
          <span class="opacity-45">·</span>
          <span class="font-mono-tech shrink-0">{{ store.doctor.active_backend_label }}</span>
          <span v-if="store.doctor.display_hz > 0" class="opacity-45 hidden sm:inline">·</span>
          <span v-if="store.doctor.display_hz > 0" class="font-mono-tech shrink-0 hidden sm:inline">{{ store.doctor.display_hz }}Hz</span>
        </template>
      </div>

      <button
        v-if="store.doctor && !store.doctor.mpv_found"
        type="button"
        class="text-[var(--accent-text)] hover:underline font-medium cursor-pointer shrink-0"
        @click="store.setupWizardOpen = true"
      >
        未检测到 MPV 核心 · 点击一键安装引擎 →
      </button>
    </footer>
  </div>
</template>

<style scoped>
.spotlight-card {
  display: grid;
  grid-template-columns: 1.14fr 1fr;
  min-height: 236px;
  border-radius: 18px;
  overflow: hidden;
  background: var(--bg-surface);
  box-shadow: var(--card-shadow);
  transition: box-shadow 0.25s ease;
}
.spotlight-card:hover {
  box-shadow: var(--card-shadow-hover);
}
@media (max-width: 900px) {
  .spotlight-card {
    grid-template-columns: 1fr;
  }
}

.spotlight-media {
  position: relative;
  min-height: 210px;
  overflow: hidden;
  cursor: pointer;
  background: #171411;
}
.spotlight-media img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
  transition: transform 0.55s cubic-bezier(0.22, 1, 0.36, 1);
}
.spotlight-card:hover .spotlight-media img {
  transform: scale(1.03);
}
.spotlight-media-scrim {
  position: absolute;
  inset: 0;
  background: linear-gradient(180deg, rgba(17, 16, 14, 0.06) 0%, rgba(17, 16, 14, 0.56) 100%);
  pointer-events: none;
}
.spotlight-media-badges {
  position: absolute;
  left: 16px;
  bottom: 14px;
}
.spotlight-live-chip {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  padding: 5px 11px;
  border-radius: 999px;
  background: rgba(17, 16, 14, 0.72);
  backdrop-filter: blur(10px);
  color: #f4f0e8;
  font-size: 11.5px;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}
.spotlight-body {
  padding: 20px 26px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  gap: 10px;
}

.cinema-gallery {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 22px 18px;
}
@media (max-width: 1180px) {
  .cinema-gallery {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
}
@media (max-width: 780px) {
  .cinema-gallery {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

.poster-cover-wrap {
  position: relative;
  aspect-ratio: 16 / 9;
  border-radius: 14px;
  overflow: hidden;
  background: var(--bg-surface-alt);
  box-shadow: var(--card-shadow);
  transition: box-shadow 0.25s ease, transform 0.25s cubic-bezier(0.22, 1, 0.36, 1);
}
.poster-card:hover .poster-cover-wrap {
  box-shadow: var(--card-shadow-hover);
  transform: translateY(-2px);
}
.poster-cover {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
  transition: transform 0.5s cubic-bezier(0.22, 1, 0.36, 1);
}
.poster-card:hover .poster-cover {
  transform: scale(1.035);
}
.poster-vignette {
  position: absolute;
  inset: 0;
  background: linear-gradient(180deg, rgba(17, 16, 14, 0) 48%, rgba(17, 16, 14, 0.62) 100%);
  pointer-events: none;
}
.poster-viewers {
  position: absolute;
  left: 10px;
  bottom: 9px;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2.5px 8px;
  border-radius: 999px;
  background: rgba(17, 16, 14, 0.66);
  backdrop-filter: blur(8px);
  color: #f4f0e8;
  font-size: 11px;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}
.poster-quality {
  position: absolute;
  right: 10px;
  bottom: 9px;
  display: inline-flex;
  align-items: center;
  padding: 2.5px 8px;
  border-radius: 999px;
  background: rgba(17, 16, 14, 0.68);
  border: 1px solid rgba(240, 184, 117, 0.28);
  backdrop-filter: blur(8px);
  color: #f3c284;
  font-size: 10.5px;
  font-weight: 600;
  letter-spacing: 0.01em;
  font-variant-numeric: tabular-nums;
  pointer-events: none;
}
.poster-heart-btn,
.poster-trash-btn {
  position: absolute;
  top: 9px;
  right: 9px;
  z-index: 10;
  width: 30px;
  height: 30px;
  border-radius: 999px;
  background: rgba(17, 16, 14, 0.52);
  backdrop-filter: blur(8px);
  color: rgba(255, 255, 255, 0.88);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  opacity: 0;
  transition: opacity 0.18s ease, background-color 0.18s ease, color 0.18s ease, transform 0.18s ease;
  cursor: pointer;
}
.poster-card:hover .poster-heart-btn,
.poster-card:hover .poster-trash-btn,
.poster-heart-btn.is-fav,
.poster-heart-btn:focus-visible,
.poster-trash-btn:focus-visible {
  opacity: 1;
}
.poster-heart-btn:hover {
  background: rgba(17, 16, 14, 0.72);
  color: var(--heart);
}
.poster-heart-btn.is-fav {
  background: var(--heart-soft);
  color: var(--heart);
}
.poster-trash-btn:hover {
  background: rgba(217, 70, 95, 0.88);
  color: #fff;
}

.poster-meta {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 10px 2px 0;
}
.poster-avatar {
  width: 30px;
  height: 30px;
  border-radius: 50%;
  object-fit: cover;
  flex-shrink: 0;
  margin-top: 1px;
}
.poster-title {
  margin: 0;
  font-size: 13.5px;
  font-weight: 600;
  line-height: 1.35;
  color: var(--text-primary);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  transition: color 0.16s ease;
}
.poster-card:hover .poster-title {
  color: var(--accent-text);
}
.poster-sub {
  margin-top: 4px;
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--text-secondary);
  min-width: 0;
}
.poster-tag {
  margin-left: auto;
  flex-shrink: 0;
  font-size: 11px;
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
}
.poster-tag.is-bluray {
  color: var(--accent-text);
  font-weight: 600;
}

/* 频道大类丝滑下划线指示器 */
.group-tab-indicator {
  position: absolute;
  left: 0;
  bottom: 0;
  height: 2px;
  border-radius: 999px;
  background: var(--accent);
  pointer-events: none;
  will-change: transform, width;
}
.group-tab-indicator.is-ready {
  transition:
    transform 0.28s cubic-bezier(0.22, 1, 0.36, 1),
    width 0.28s cubic-bezier(0.22, 1, 0.36, 1),
    opacity 0.18s ease;
}

/* 子分区胶囊丝滑暖色滑块（支持多行自由滑移） */
.subcat-pill-indicator {
  position: absolute;
  top: 0;
  left: 0;
  z-index: 0;
  border-radius: 9999px;
  background: var(--accent-soft);
  box-shadow: inset 0 0 0 1px var(--accent-border);
  pointer-events: none;
  will-change: transform, width, height;
}
.subcat-pill-indicator.is-ready {
  transition:
    transform 0.28s cubic-bezier(0.22, 1, 0.36, 1),
    width 0.28s cubic-bezier(0.22, 1, 0.36, 1),
    height 0.24s cubic-bezier(0.22, 1, 0.36, 1),
    opacity 0.18s ease;
}

/* 分区静默加载时的发丝级流光条 */
.cat-progress-bar {
  position: absolute;
  left: 0;
  right: 0;
  bottom: -1px;
  height: 2px;
  overflow: hidden;
  pointer-events: none;
  border-radius: 999px;
}
.cat-progress-runner {
  display: block;
  width: 36%;
  height: 100%;
  border-radius: 999px;
  background: linear-gradient(90deg, transparent, var(--accent), transparent);
  animation: velo-cat-progress 1.05s cubic-bezier(0.4, 0, 0.2, 1) infinite;
}
@keyframes velo-cat-progress {
  0% {
    transform: translate3d(-110%, 0, 0);
  }
  100% {
    transform: translate3d(380%, 0, 0);
  }
}

/* 大类切换时子分区行轻柔淡入 */
.velo-subcat-fade-enter-active {
  transition: opacity 0.18s ease, transform 0.22s cubic-bezier(0.22, 1, 0.36, 1);
}
.velo-subcat-fade-leave-active {
  transition: opacity 0.12s ease, transform 0.14s ease;
}
.velo-subcat-fade-enter-from {
  opacity: 0;
  transform: translate3d(0, 4px, 0);
}
.velo-subcat-fade-leave-to {
  opacity: 0;
  transform: translate3d(0, -3px, 0);
}

/* 分区房间画廊方向性丝滑切换（零整页刷新） */
.velo-cat-left-enter-active,
.velo-cat-right-enter-active {
  transition:
    opacity 0.22s cubic-bezier(0.22, 1, 0.36, 1),
    transform 0.26s cubic-bezier(0.22, 1, 0.36, 1);
}
.velo-cat-left-leave-active,
.velo-cat-right-leave-active {
  transition:
    opacity 0.13s cubic-bezier(0.4, 0, 1, 1),
    transform 0.15s cubic-bezier(0.4, 0, 1, 1);
}
.velo-cat-left-enter-from {
  opacity: 0;
  transform: translate3d(18px, 0, 0);
}
.velo-cat-left-leave-to {
  opacity: 0;
  transform: translate3d(-12px, 0, 0);
}
.velo-cat-right-enter-from {
  opacity: 0;
  transform: translate3d(-18px, 0, 0);
}
.velo-cat-right-leave-to {
  opacity: 0;
  transform: translate3d(12px, 0, 0);
}

@media (prefers-reduced-motion: reduce) {
  .group-tab-indicator.is-ready,
  .subcat-pill-indicator.is-ready,
  .velo-subcat-fade-enter-active,
  .velo-subcat-fade-leave-active,
  .velo-cat-left-enter-active,
  .velo-cat-left-leave-active,
  .velo-cat-right-enter-active,
  .velo-cat-right-leave-active {
    transition-duration: 0.06s !important;
  }
  .velo-cat-left-enter-from,
  .velo-cat-left-leave-to,
  .velo-cat-right-enter-from,
  .velo-cat-right-leave-to,
  .velo-subcat-fade-enter-from,
  .velo-subcat-fade-leave-to {
    transform: none !important;
  }
  .cat-progress-runner {
    animation: none;
    width: 100%;
    opacity: 0.65;
  }
}
</style>
