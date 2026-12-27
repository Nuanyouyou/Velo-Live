<script setup lang="ts">
import { onMounted, onBeforeUnmount, computed } from "vue";
import { Loader2, AlertTriangle } from "lucide-vue-next";
import { useAppStore } from "./stores/app";
import { initThemeSync } from "./composables/useTheme";
import TitleBar from "./components/TitleBar.vue";
import LeftSidebar from "./components/LeftSidebar.vue";
import HomeView from "./views/HomeView.vue";
import LiveRoomView from "./views/LiveRoomView.vue";
import SettingsView from "./views/SettingsView.vue";
import FullscreenHudView from "./views/FullscreenHudView.vue";
import FullscreenTopHudView from "./views/FullscreenTopHudView.vue";
import ContextMenuView from "./views/ContextMenuView.vue";
import StatsMonitorView from "./views/StatsMonitorView.vue";
import MiniHudView from "./views/MiniHudView.vue";
import CloseDialogView from "./views/CloseDialogView.vue";
import BarPopoverView from "./views/BarPopoverView.vue";
import AuthDialogView from "./views/AuthDialogView.vue";
import SetupWizardModal from "./components/SetupWizardModal.vue";
import UpdateModal from "./components/UpdateModal.vue";

initThemeSync();

const hash = computed(() => window.location.hash);
const isBottomHud = computed(() => hash.value === "#/hud");
const isTopHud = computed(() => hash.value === "#/hud-top");
const isCtxMenu = computed(() => hash.value === "#/ctx-menu");
const isStatsHud = computed(() => hash.value === "#/stats-hud");
const isMiniHud = computed(() => hash.value === "#/mini-hud");
const isCloseDialog = computed(() => hash.value === "#/close-dialog");
const isBarPopover = computed(() => hash.value === "#/bar-popover");
const isAuthDialog = computed(() => hash.value === "#/auth-dialog");
const isOverlayWindow = computed(
  () =>
    isBottomHud.value ||
    isTopHud.value ||
    isCtxMenu.value ||
    isStatsHud.value ||
    isMiniHud.value ||
    isCloseDialog.value ||
    isBarPopover.value ||
    isAuthDialog.value
);

const store = useAppStore();

const pageTransitionName = computed(() =>
  store.pageDirection === "forward" ? "view-forward" : "view-backward"
);

function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable;
}

function onKeyDown(e: KeyboardEvent) {
  if (isOverlayWindow.value || isTypingTarget(e.target)) return;
  if (e.ctrlKey || e.altKey || e.metaKey) return;

  const key = e.key.toLowerCase();
  if ((key === "f" || e.key === "F11") && store.activePage === "live") {
    e.preventDefault();
    store.setFullscreen(!store.isFullscreen);
  } else if (e.key === "Escape" && (store.isFullscreen || store.isWindowFullscreen)) {
    e.preventDefault();
    if (store.isFullscreen) {
      store.setFullscreen(false);
    } else {
      store.setWindowFullscreen(false);
    }
  } else if (key === "t" && store.activePage === "live" && store.currentRoom) {
    e.preventDefault();
    store.setWindowFullscreen(!store.isWindowFullscreen);
  } else if (key === "m" && store.activePage === "live") {
    e.preventDefault();
    store.updateVisualLive({ muted: !store.config.visual.muted }, true);
    store.showToast(store.config.visual.muted ? "已静音" : "已取消静音", 1200);
  } else if (e.code === "Space" && store.activePage === "live") {
    e.preventDefault();
    store.updateVisualLive({ paused: !store.telemetry.paused }, true);
  } else if (key === "d" && store.activePage === "live") {
    e.preventDefault();
    store.updateDanmakuLive({ enabled: !store.config.danmaku.enabled }, true);
    store.showToast(store.config.danmaku.enabled ? "弹幕已开启" : "弹幕已隐藏", 1200);
  } else if (key === "i" && store.activePage === "live") {
    e.preventDefault();
    store.toggleStatsMonitor();
  } else if (key === "p" && store.activePage === "live" && store.currentRoom) {
    e.preventDefault();
    store.setMiniMode(!store.isMiniMode);
  }
}

onMounted(() => {
  if (!isOverlayWindow.value) {
    store.init();
    window.addEventListener("keydown", onKeyDown);
  }
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeyDown);
});
</script>

<template>
  <FullscreenHudView v-if="isBottomHud" />
  <FullscreenTopHudView v-else-if="isTopHud" />
  <ContextMenuView v-else-if="isCtxMenu" />
  <StatsMonitorView v-else-if="isStatsHud" />
  <MiniHudView v-else-if="isMiniHud" />
  <CloseDialogView v-else-if="isCloseDialog" />
  <BarPopoverView v-else-if="isBarPopover" />
  <AuthDialogView v-else-if="isAuthDialog" />

  <div
    v-else
    class="theme-surface w-full h-full flex flex-row overflow-hidden"
    :class="
      store.isMiniMode || store.isWindowFullscreen
        ? 'cinema-surface ring-1 ring-white/15'
        : 'bg-[var(--bg-canvas)] text-[var(--text-primary)]'
    "
  >
    <LeftSidebar />

    <div class="flex-1 min-w-0 h-full flex flex-col overflow-hidden">
      <TitleBar />

      <div v-if="!store.ready" class="flex-1 flex flex-col items-center justify-center gap-3 p-6 text-center">
        <template v-if="store.initError">
          <AlertTriangle class="w-8 h-8 text-red-500" />
          <p class="text-sm font-medium text-[var(--text-primary)]">本地服务启动失败</p>
          <p class="text-xs text-[var(--text-secondary)] max-w-md">{{ store.initError }}</p>
        </template>
        <template v-else>
          <Loader2 class="w-6 h-6 text-[var(--accent)] animate-spin" />
          <p class="text-xs text-[var(--text-muted)]">正在启动流帧 Velo 本地引擎...</p>
        </template>
      </div>

      <main v-else class="relative flex-1 flex overflow-hidden min-h-0">
        <Transition :name="pageTransitionName">
          <HomeView v-show="store.activePage === 'home'" key="home" class="absolute inset-0" />
        </Transition>
        <Transition :name="pageTransitionName">
          <LiveRoomView v-show="store.activePage === 'live'" key="live" class="absolute inset-0" />
        </Transition>
        <Transition :name="pageTransitionName">
          <SettingsView v-if="store.activePage === 'settings'" key="settings" class="absolute inset-0" />
        </Transition>
      </main>
    </div>

    <SetupWizardModal />
    <UpdateModal />

    <!-- 直播间模式下停靠在顶部 54px 房头条安全区，绝不被 MPV Win32 原生视频窗口遮挡 -->
    <Transition name="toast-pop">
      <div
        v-if="store.toastMessage"
        class="fixed z-50 px-3.5 py-2 rounded-xl bg-[var(--menu-bg)] border border-[var(--border-subtle)] backdrop-blur-md text-xs font-medium text-[var(--text-primary)] flex items-center gap-2.5 max-w-[min(560px,calc(100vw-36px))]"
        :class="
          store.activePage === 'live' &&
          !store.isFullscreen &&
          !store.isMiniMode &&
          !store.isWindowFullscreen
            ? 'top-[62px] left-1/2 -translate-x-1/2'
            : 'bottom-8 right-6'
        "
        :style="{ boxShadow: 'var(--menu-shadow)' }"
      >
        <span class="truncate">{{ store.toastMessage }}</span>
        <button
          v-if="store.toastAction"
          type="button"
          class="shrink-0 px-2.5 py-1 rounded-lg bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-fg)] text-[11px] font-semibold transition-colors cursor-pointer"
          @click="store.toastAction.onClick()"
        >
          {{ store.toastAction.label }}
        </button>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.toast-pop-enter-active,
.toast-pop-leave-active {
  transition: opacity 0.18s cubic-bezier(0.22, 1, 0.36, 1), transform 0.22s cubic-bezier(0.22, 1, 0.36, 1);
}
.toast-pop-enter-from,
.toast-pop-leave-to {
  opacity: 0;
  transform: translateY(6px) scale(0.97);
}
</style>
