<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  CheckCircle2,
  Eye,
  EyeOff,
  Loader2,
  QrCode,
  RefreshCw,
  Save,
  X,
} from "lucide-vue-next";
import { api, tauriBridge, waitForBackend } from "../api/client";
import { initThemeSync } from "../composables/useTheme";
import PlatformIcon from "../components/PlatformIcon.vue";
import DouyuCookieGuide from "../components/DouyuCookieGuide.vue";
import type { AuthDialogPayload, BiliQrSession } from "../types";

const payload = ref<AuthDialogPayload>({
  platform: "bilibili",
  quality_code: "",
  quality_label: "",
});
const openSeq = ref(0);
const busy = ref(false);
const errorMsg = ref("");
const successMsg = ref("");

// B站扫码状态
const biliQr = ref<BiliQrSession | null>(null);
const biliQrLoading = ref(false);
const biliQrStatus = ref("");
const biliQrExpired = ref(false);
const biliManualCookie = ref("");
let qrPollTimer: number | null = null;

// 斗鱼 Cookie 状态
const douyuCookie = ref("");
const showDouyuCookie = ref(false);

const cleanQualityLabel = computed(() =>
  (payload.value.quality_label || "")
    .replace(/\s*[·(（]\s*需(?:登录|斗鱼Cookie|Cookie)[)）]?/g, "")
    .trim()
);

function stopQrPolling() {
  if (qrPollTimer !== null) {
    window.clearInterval(qrPollTimer);
    qrPollTimer = null;
  }
}

async function applyPayload(raw: string) {
  stopQrPolling();
  busy.value = false;
  errorMsg.value = "";
  successMsg.value = "";
  biliQr.value = null;
  biliQrStatus.value = "";
  biliQrExpired.value = false;
  biliManualCookie.value = "";

  try {
    const parsed = JSON.parse(raw || "{}") as Partial<AuthDialogPayload>;
    payload.value = {
      platform: parsed.platform === "douyu" ? "douyu" : "bilibili",
      quality_code: parsed.quality_code || "",
      quality_label: parsed.quality_label || "",
    };
  } catch {
    payload.value = { platform: "bilibili", quality_code: "", quality_label: "" };
  }
  openSeq.value += 1;

  if (payload.value.platform === "bilibili") {
    await startBiliQr();
  } else {
    try {
      const cfg = await api.getConfig();
      douyuCookie.value = cfg.douyu_cookie || "";
    } catch {
      douyuCookie.value = "";
    }
  }
}

async function startBiliQr() {
  stopQrPolling();
  biliQrLoading.value = true;
  biliQrExpired.value = false;
  errorMsg.value = "";
  biliQrStatus.value = "正在向 B站申请登录二维码...";
  try {
    const session = await api.createBiliQr();
    biliQr.value = session;
    biliQrStatus.value = "请打开哔哩哔哩 App 扫一扫";
    const key = session.qrcode_key;
    qrPollTimer = window.setInterval(async () => {
      try {
        const res = await api.pollBiliQr(key);
        biliQrStatus.value = res.message;
        if (res.status === "confirmed") {
          stopQrPolling();
          await finishAndSwitchQuality(
            res.user?.uname
              ? `已登录 ${res.user.uname}，正在切换高画质...`
              : "B站登录成功，正在切换高画质..."
          );
        } else if (res.status === "expired") {
          stopQrPolling();
          biliQrExpired.value = true;
        }
      } catch {
        // ignore transient poll error
      }
    }, 2000);
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err);
    biliQrStatus.value = "";
  } finally {
    biliQrLoading.value = false;
  }
}

async function saveBiliManualCookie() {
  const val = biliManualCookie.value.trim();
  if (!val) {
    errorMsg.value = "请先粘贴 B站 SESSDATA 或完整 Cookie";
    return;
  }
  busy.value = true;
  errorMsg.value = "";
  try {
    const cfg = await api.getConfig();
    cfg.bilibili_cookie = val;
    await api.saveConfig(cfg);
    await finishAndSwitchQuality("B站 Cookie 已保存，正在切换高画质...");
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err);
    busy.value = false;
  }
}

async function saveDouyuCookie() {
  const val = douyuCookie.value.trim();
  if (!val) {
    errorMsg.value = "请先粘贴从浏览器复制的斗鱼 Cookie";
    return;
  }
  busy.value = true;
  errorMsg.value = "";
  try {
    const cfg = await api.getConfig();
    cfg.douyu_cookie = val;
    await api.saveConfig(cfg);
    await finishAndSwitchQuality("斗鱼 Cookie 已保存，正在切换原画...");
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err);
    busy.value = false;
  }
}

async function finishAndSwitchQuality(msg: string) {
  busy.value = true;
  successMsg.value = msg;
  try {
    const cfg = await api.getConfig();
    if (payload.value.quality_code) {
      await api.reloadEngine({
        engine: cfg.engine,
        quality: payload.value.quality_code,
      });
    }
    await tauriBridge.dispatchPlayerAction("sync_config");
    await tauriBridge.dispatchPlayerAction("sync_player");
  } catch {
    // 即使重载流失败也同步配置并关闭弹窗，让主界面展示状态
    await tauriBridge.dispatchPlayerAction("sync_config");
  }
  window.setTimeout(async () => {
    busy.value = false;
    await tauriBridge.hideAuthDialog();
  }, 550);
}

async function cancel() {
  stopQrPolling();
  await tauriBridge.hideAuthDialog();
}

function startDialogDrag(e: MouseEvent) {
  if (e.button !== 0 || !tauriBridge.isTauri()) return;
  getCurrentWindow().startDragging().catch(() => {});
}

onMounted(async () => {
  document.documentElement.classList.add("hud-mode");
  initThemeSync();
  try {
    await waitForBackend();
  } catch {
    // ignore
  }
  if (tauriBridge.isTauri()) {
    await listen<string>("velo://auth-dialog-opened", (ev) => {
      applyPayload(ev.payload || "{}");
    });
    await listen("velo://auth-dialog-closed", () => {
      stopQrPolling();
    });
    try {
      const initial = await tauriBridge.getAuthDialogPayload();
      if (initial && initial !== "{}") {
        await applyPayload(initial);
      }
    } catch {
      // ignore
    }
  }
});

onBeforeUnmount(() => {
  stopQrPolling();
});
</script>

<template>
  <div
    class="w-full h-full p-2.5 bg-transparent select-none flex items-center justify-center cursor-move"
    @mousedown.self="startDialogDrag"
  >
    <dialog
      :key="openSeq"
      open
      aria-labelledby="auth-dlg-title"
      class="menu-pop-enter relative m-0 w-full max-h-full overflow-y-auto rounded-2xl bg-[var(--menu-bg)] backdrop-blur-xl text-[var(--text-primary)] p-5 border-0 cursor-default"
      style="box-shadow: var(--menu-shadow); overscroll-behavior: contain;"
      @keydown.esc.prevent="cancel"
      @mousedown.self="startDialogDrag"
    >
      <!-- 顶部标题（按住标题栏或弹窗边缘可自由拖动） -->
      <div
        class="flex items-start justify-between gap-3 pb-3.5 border-b border-[var(--border-subtle)] cursor-move"
        @mousedown.self="startDialogDrag"
      >
        <div
          class="flex items-center gap-2.5 min-w-0 flex-1 cursor-move"
          @mousedown="startDialogDrag"
        >
          <PlatformIcon :platform="payload.platform" :size="26" class="pointer-events-none" />
          <div class="min-w-0 pointer-events-none">
            <h1
              id="auth-dlg-title"
              class="font-display text-[15px] font-semibold text-[var(--text-primary)] leading-tight truncate"
            >
              {{
                payload.platform === "douyu"
                  ? "填入斗鱼 Cookie 解锁原画"
                  : "扫码登录 B站解锁高画质"
              }}
            </h1>
            <p class="text-[11.5px] text-[var(--text-muted)] mt-0.5 truncate">
              <template v-if="cleanQualityLabel">
                解锁后将自动切换至「{{ cleanQualityLabel }}」
              </template>
              <template v-else>
                仅保存在本机配置文件，绝不上传第三方服务器
              </template>
            </p>
          </div>
        </div>

        <button
          type="button"
          aria-label="关闭"
          title="取消 (ESC)"
          class="w-7 h-7 rounded-lg hover:bg-[var(--bg-hover)] text-[var(--text-muted)] hover:text-[var(--text-primary)] flex items-center justify-center transition-colors cursor-pointer shrink-0"
          @click="cancel"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- 成功横幅 -->
      <div
        v-if="successMsg"
        class="mt-4 p-3 rounded-xl bg-emerald-500/12 border border-emerald-500/35 text-emerald-500 text-[12px] font-medium flex items-center gap-2"
      >
        <CheckCircle2 class="w-4 h-4 shrink-0" />
        <span>{{ successMsg }}</span>
      </div>

      <!-- 错误提示 -->
      <div
        v-if="errorMsg"
        class="mt-3 p-2.5 rounded-xl bg-red-500/10 border border-red-500/30 text-red-500 text-[11.5px]"
      >
        {{ errorMsg }}
      </div>

      <!-- ===================== B站扫码登录视图 ===================== -->
      <div v-if="payload.platform === 'bilibili'" class="mt-4 space-y-4">
        <div class="flex flex-col items-center text-center">
          <div
            class="relative w-[176px] h-[176px] p-2.5 rounded-2xl bg-white shadow-md border border-black/10 flex items-center justify-center"
          >
            <Loader2
              v-if="biliQrLoading"
              class="w-7 h-7 text-[var(--accent)] animate-spin"
            />
            <div
              v-else-if="biliQr"
              class="w-full h-full [&>svg]:w-full [&>svg]:h-full"
              :class="biliQrExpired ? 'opacity-25 blur-[1px]' : ''"
              v-html="biliQr.svg"
            />
            <button
              v-else
              type="button"
              class="px-3 py-1.5 rounded-lg bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-fg)] text-xs font-medium flex items-center gap-1.5 cursor-pointer"
              @click="startBiliQr"
            >
              <QrCode class="w-3.5 h-3.5" />
              <span>生成二维码</span>
            </button>

            <!-- 过期遮罩刷新 -->
            <div
              v-if="biliQrExpired"
              class="absolute inset-0 flex flex-col items-center justify-center bg-black/35 rounded-2xl backdrop-blur-[1px]"
            >
              <button
                type="button"
                class="velo-press h-8 px-3 rounded-xl bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-fg)] text-[12px] font-medium flex items-center gap-1.5 shadow-lg cursor-pointer"
                @click="startBiliQr"
              >
                <RefreshCw class="w-3.5 h-3.5" />
                <span>刷新二维码</span>
              </button>
            </div>
          </div>

          <div class="mt-3 text-[12.5px] font-medium text-[var(--text-primary)]">
            {{ biliQrStatus || "请使用哔哩哔哩 App 扫码登录" }}
          </div>
          <p class="mt-1 text-[11px] text-[var(--text-muted)] max-w-[360px] leading-relaxed">
            直连官方 <code class="font-mono-tech">passport.bilibili.com</code> 鉴权，确认后自动保存 <code class="font-mono-tech">SESSDATA</code> 至本机并解锁 1080P60 原画与 120fps 补帧。
          </p>
        </div>

        <!-- 手动 Cookie 折叠备用 -->
        <details class="pt-3 border-t border-[var(--border-subtle)] text-xs">
          <summary class="cursor-pointer select-none text-[11.5px] text-[var(--text-muted)] hover:text-[var(--text-primary)] transition-colors">
            不方便扫码？手动粘贴 B站 Cookie / SESSDATA
          </summary>
          <div class="mt-2.5 flex gap-2">
            <input
              v-model="biliManualCookie"
              type="password"
              autocomplete="off"
              placeholder="粘贴 SESSDATA=... 或完整 Cookie"
              class="flex-1 h-8 px-2.5 rounded-xl bg-[var(--bg-input)] border border-[var(--border-subtle)] text-[11.5px] font-mono-tech text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
            />
            <button
              type="button"
              :disabled="busy"
              class="velo-press h-8 px-3 rounded-xl bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white text-[11.5px] font-medium shrink-0 cursor-pointer disabled:opacity-50"
              @click="saveBiliManualCookie"
            >
              保存并切换
            </button>
          </div>
        </details>

        <div class="flex items-center justify-between pt-2 border-t border-[var(--border-subtle)]">
          <button
            type="button"
            :disabled="biliQrLoading"
            class="h-8 px-3 rounded-xl hover:bg-[var(--bg-hover)] text-[11.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center gap-1.5 transition-colors cursor-pointer disabled:opacity-40"
            @click="startBiliQr"
          >
            <RefreshCw class="w-3.5 h-3.5" :class="biliQrLoading ? 'animate-spin' : ''" />
            <span>重新获取二维码</span>
          </button>
          <button
            type="button"
            class="h-8 px-3.5 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-active)] text-[12px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
            @click="cancel"
          >
            暂不登录
          </button>
        </div>
      </div>

      <!-- ===================== 斗鱼填入 Cookie 视图 ===================== -->
      <div v-else class="mt-4 space-y-3.5">
        <div class="space-y-1.5">
          <label for="douyu-cookie-dlg-input" class="block text-[12px] font-medium text-[var(--text-primary)]">
            斗鱼完整 Cookie
          </label>
          <div class="relative flex items-center">
            <input
              id="douyu-cookie-dlg-input"
              v-model="douyuCookie"
              autofocus
              :type="showDouyuCookie ? 'text' : 'password'"
              autocomplete="off"
              placeholder="粘贴包含 dy_did 与 acf_auth 的完整斗鱼 Cookie..."
              class="w-full h-9 pl-3 pr-9 rounded-xl bg-[var(--bg-input)] border border-[var(--border-subtle)] text-xs font-mono-tech text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)] select-text"
              @keydown.enter.prevent="saveDouyuCookie"
            />
            <button
              type="button"
              :aria-label="showDouyuCookie ? '隐藏 Cookie' : '显示 Cookie'"
              class="absolute right-2 w-6 h-6 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-muted)] hover:text-[var(--text-primary)] flex items-center justify-center cursor-pointer"
              @click="showDouyuCookie = !showDouyuCookie"
            >
              <EyeOff v-if="showDouyuCookie" class="w-3.5 h-3.5" />
              <Eye v-else class="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        <DouyuCookieGuide compact />

        <div class="flex items-center justify-end gap-2 pt-2 border-t border-[var(--border-subtle)]">
          <button
            type="button"
            class="h-8 px-3.5 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-active)] text-[12px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
            @click="cancel"
          >
            取消
          </button>
          <button
            type="button"
            :disabled="busy || !douyuCookie.trim()"
            class="velo-press h-8 px-4 rounded-xl bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white text-[12px] font-medium flex items-center gap-1.5 transition-colors cursor-pointer disabled:opacity-45"
            @click="saveDouyuCookie"
          >
            <Loader2 v-if="busy" class="w-3.5 h-3.5 animate-spin" />
            <Save v-else class="w-3.5 h-3.5" />
            <span>保存并切换画质</span>
          </button>
        </div>
      </div>
    </dialog>
  </div>
</template>
