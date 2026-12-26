<script setup lang="ts">
import { onMounted, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import { Minus, Power, X } from "lucide-vue-next";
import { api, tauriBridge, waitForBackend } from "../api/client";
import { initThemeSync } from "../composables/useTheme";
import VeloLogo from "../components/VeloLogo.vue";
import type { CloseBehavior } from "../types";

const rememberChoice = ref(false);
const busy = ref(false);
const openSeq = ref(0);

onMounted(async () => {
  document.documentElement.classList.add("hud-mode");
  initThemeSync();
  if (tauriBridge.isTauri()) {
    await listen("velo://close-dialog-opened", () => {
      rememberChoice.value = false;
      busy.value = false;
      openSeq.value += 1;
    });
  }
  try {
    await waitForBackend();
  } catch {
    // ignore
  }
});

async function cancel() {
  await tauriBridge.hideCloseDialog();
}

async function choose(action: Exclude<CloseBehavior, "ask">) {
  if (busy.value) return;
  busy.value = true;
  try {
    if (rememberChoice.value) {
      const cfg = await api.getConfig();
      cfg.close_behavior = action;
      await api.saveConfig(cfg);
      await tauriBridge.dispatchPlayerAction("sync_config");
    }
  } catch {
    // ignore save error so close/minimize still succeeds
  }

  await tauriBridge.hideCloseDialog();
  if (action === "minimize") {
    await tauriBridge.minimizeMainApp();
  } else {
    await tauriBridge.closeApp();
  }
}
</script>

<template>
  <div class="w-full h-full p-2.5 bg-transparent select-none flex items-center justify-center">
    <dialog
      :key="openSeq"
      open
      aria-labelledby="close-dlg-title"
      class="menu-pop-enter relative m-0 w-full rounded-2xl bg-[var(--menu-bg)] backdrop-blur-xl text-[var(--text-primary)] p-5 border-0"
      style="box-shadow: var(--menu-shadow);"
      @keydown.esc.prevent="cancel"
    >
      <!-- 标题栏 -->
      <div class="flex items-start justify-between gap-3">
        <div class="flex items-center gap-2.5">
          <VeloLogo :size="26" />
          <div>
            <h1 id="close-dlg-title" class="font-display text-[15px] font-semibold text-[var(--text-primary)] leading-tight">
              关闭 流帧直播 · Velo Live
            </h1>
            <p class="text-[11.5px] text-[var(--text-muted)] mt-0.5">
              请选择点击关闭按钮时的行为
            </p>
          </div>
        </div>

        <button
          type="button"
          aria-label="取消"
          title="取消 (ESC)"
          class="w-7 h-7 rounded-lg hover:bg-[var(--bg-hover)] text-[var(--text-muted)] hover:text-[var(--text-primary)] flex items-center justify-center transition-colors cursor-pointer"
          @click="cancel"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- 两个清晰选择项 -->
      <div class="grid grid-cols-2 gap-2.5 mt-4">
        <button
          type="button"
          autofocus
          :disabled="busy"
          class="group p-3.5 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-[var(--accent-soft)] border border-[var(--border-subtle)] hover:border-[var(--accent)] text-left transition-all cursor-pointer disabled:opacity-50"
          @click="choose('minimize')"
        >
          <div class="w-8 h-8 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-[var(--accent)] flex items-center justify-center mb-2">
            <Minus class="w-4 h-4" />
          </div>
          <div class="text-[13px] font-semibold text-[var(--text-primary)]">最小化窗口</div>
          <div class="text-[11px] text-[var(--text-muted)] mt-0.5 leading-snug">
            收起到任务栏继续保留
          </div>
        </button>

        <button
          type="button"
          :disabled="busy"
          class="group p-3.5 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-red-500/12 border border-[var(--border-subtle)] hover:border-red-500/60 text-left transition-all cursor-pointer disabled:opacity-50"
          @click="choose('exit')"
        >
          <div class="w-8 h-8 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-red-500 flex items-center justify-center mb-2">
            <Power class="w-4 h-4" />
          </div>
          <div class="text-[13px] font-semibold text-[var(--text-primary)]">直接关闭软件</div>
          <div class="text-[11px] text-[var(--text-muted)] mt-0.5 leading-snug">
            彻底停止拉流并退出程序
          </div>
        </button>
      </div>

      <!-- 底部记住选择 + 取消 -->
      <div class="mt-4 pt-3 border-t border-[var(--border-subtle)] flex items-center justify-between gap-2">
        <label class="flex items-center gap-2 text-[12px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer">
          <input
            v-model="rememberChoice"
            type="checkbox"
            class="w-3.5 h-3.5 cursor-pointer"
          />
          <span>以后都执行此操作，不再询问</span>
        </label>

        <button
          type="button"
          class="px-2.5 py-1 rounded-lg hover:bg-[var(--bg-hover)] text-[11.5px] text-[var(--text-muted)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
          @click="cancel"
        >
          取消
        </button>
      </div>
    </dialog>
  </div>
</template>
