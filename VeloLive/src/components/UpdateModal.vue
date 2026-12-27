<script setup lang="ts">
import { computed, ref } from "vue";
import {
  Sparkles,
  Download,
  ExternalLink,
  X,
  CheckCircle2,
  AlertTriangle,
  Loader2,
  Rocket,
  Zap,
} from "lucide-vue-next";
import { useAppStore } from "../stores/app";
import { tauriBridge } from "../api/client";

const store = useAppStore();
const useMirror = ref(true);

const info = computed(() => store.updateInfo);
const prog = computed(() => store.updateProgress);

const isDownloading = computed(
  () => prog.value.stage === "probing" || prog.value.stage === "downloading"
);
const isReady = computed(() => prog.value.stage === "ready");
const isInstalling = computed(() => prog.value.stage === "installing");
const isError = computed(() => prog.value.stage === "error");

interface NoteBlock {
  kind: "heading" | "bullet" | "text";
  text: string;
}

const formattedNotes = computed<NoteBlock[]>(() => {
  const raw = (info.value?.notes || "").trim();
  if (!raw) {
    return [{ kind: "text", text: "包含性能优化、体验打磨与问题修复，建议更新至最新版本。" }];
  }
  const lines = raw.split(/\r?\n/);
  const out: NoteBlock[] = [];
  for (const line of lines) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    // 跳过安装表 Markdown 表格行，保持弹窗阅读聚焦在更新亮点
    if (trimmed.startsWith("|")) continue;
    const cleaned = trimmed
      .replace(/\*\*(.*?)\*\*/g, "$1")
      .replace(/`([^`]+)`/g, "$1");
    if (cleaned.startsWith("### ") || cleaned.startsWith("## ")) {
      const heading = cleaned.replace(/^#{2,4}\s*/, "").trim();
      if (heading.includes("安装包说明")) break;
      out.push({ kind: "heading", text: heading });
    } else if (cleaned.startsWith("- ") || cleaned.startsWith("* ")) {
      out.push({ kind: "bullet", text: cleaned.slice(2).trim() });
    } else {
      out.push({ kind: "text", text: cleaned });
    }
  }
  return out.length
    ? out
    : [{ kind: "text", text: "包含性能优化、体验打磨与问题修复，建议更新至最新版本。" }];
});

function formatBytes(n: number): string {
  if (!n || n <= 0) return "";
  if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MB`;
  if (n >= 1024) return `${Math.round(n / 1024)} KB`;
  return `${n} B`;
}

function handleDirectDownload() {
  store.startUpdateDownload(useMirror.value);
}

function handleInstallNow() {
  store.installDownloadedUpdate();
}

function handleOpenGithub() {
  const url = info.value?.release_url || "https://github.com/Nuanyouyou/Velo-Live/releases";
  tauriBridge.openExternalUrl(url);
}

function handleClose() {
  if (isDownloading.value) {
    store.cancelUpdateDownload();
  }
  store.updateModalOpen = false;
}
</script>

<template>
  <Transition name="fade">
    <div
      v-if="store.updateModalOpen && info"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 backdrop-blur-sm p-4"
      @click.self="handleClose"
    >
      <div
        class="w-full max-w-[520px] rounded-[22px] bg-[var(--bg-surface)] border border-[var(--border-subtle)] shadow-2xl overflow-hidden flex flex-col max-h-[84vh]"
      >
        <!-- 顶部标题栏 -->
        <div
          class="px-5 pt-5 pb-4 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)]/60 flex items-start justify-between gap-3"
        >
          <div class="flex items-start gap-3 min-w-0">
            <div
              class="w-10 h-10 rounded-2xl bg-[var(--accent-soft)] border border-[var(--accent-border)] text-[var(--accent)] flex items-center justify-center shrink-0"
            >
              <Sparkles class="w-5 h-5" />
            </div>
            <div class="min-w-0">
              <div class="flex items-center gap-2 flex-wrap">
                <h2 class="font-display text-[16px] font-bold text-[var(--text-primary)] m-0">
                  发现新版本
                </h2>
                <span
                  class="px-2 py-0.5 rounded-full bg-[var(--accent-soft)] border border-[var(--accent-border)] text-[var(--accent)] font-mono-tech text-[11px] font-semibold"
                >
                  v{{ info.current_version }} → v{{ info.latest_version }}
                </span>
              </div>
              <p class="text-[11.5px] text-[var(--text-muted)] mt-1 m-0">
                流帧直播 · Velo Live Windows 桌面端
                <template v-if="info.published_at"> · {{ info.published_at }}</template>
                <template v-if="info.size_bytes"> · {{ formatBytes(info.size_bytes) }}</template>
              </p>
            </div>
          </div>

          <button
            type="button"
            title="关闭"
            class="w-7 h-7 rounded-lg hover:bg-[var(--bg-hover)] text-[var(--text-muted)] hover:text-[var(--text-primary)] flex items-center justify-center transition-colors cursor-pointer shrink-0"
            @click="handleClose"
          >
            <X class="w-4 h-4" />
          </button>
        </div>

        <!-- 更新日志内容 -->
        <div class="px-5 py-4 overflow-y-auto space-y-2.5 flex-1 min-h-0">
          <div class="text-[11.5px] font-semibold text-[var(--text-secondary)] tracking-wide">
            本次更新内容
          </div>
          <div
            class="p-3.5 rounded-2xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] space-y-2 text-[12.5px] leading-relaxed"
          >
            <template v-for="(block, idx) in formattedNotes" :key="idx">
              <div
                v-if="block.kind === 'heading'"
                class="font-semibold text-[var(--text-primary)] pt-1 first:pt-0 text-[12.5px]"
              >
                {{ block.text }}
              </div>
              <div
                v-else-if="block.kind === 'bullet'"
                class="flex items-start gap-2 text-[var(--text-secondary)] text-[12px]"
              >
                <span class="w-1.5 h-1.5 rounded-full bg-[var(--accent)] mt-[7px] shrink-0" />
                <span class="break-words">{{ block.text }}</span>
              </div>
              <p v-else class="text-[var(--text-secondary)] text-[12px] m-0 break-words">
                {{ block.text }}
              </p>
            </template>
          </div>

          <!-- 国内镜像加速开关 -->
          <label
            v-if="!isDownloading && !isReady"
            class="flex items-center gap-2.5 pt-1 text-[12px] text-[var(--text-secondary)] cursor-pointer select-none"
          >
            <input
              v-model="useMirror"
              type="checkbox"
              class="accent-[var(--accent)] w-3.5 h-3.5 rounded cursor-pointer"
            />
            <Zap class="w-3.5 h-3.5 text-[var(--accent)] shrink-0" />
            <span>启用国内镜像自动测速加速（海外 / 香港网络亦会自动择优直连）</span>
          </label>

          <!-- 下载进度区 -->
          <div
            v-if="isDownloading || isReady || isInstalling || isError"
            class="p-3.5 rounded-2xl border space-y-2"
            :class="
              isError
                ? 'bg-red-500/8 border-red-500/30'
                : isReady
                  ? 'bg-emerald-500/8 border-emerald-500/30'
                  : 'bg-[var(--bg-surface-alt)] border-[var(--border-subtle)]'
            "
          >
            <div class="flex items-center justify-between gap-2 text-[12px]">
              <div class="flex items-center gap-2 min-w-0">
                <Loader2
                  v-if="isDownloading || isInstalling"
                  class="w-3.5 h-3.5 text-[var(--accent)] animate-spin shrink-0"
                />
                <CheckCircle2
                  v-else-if="isReady"
                  class="w-3.5 h-3.5 text-emerald-500 shrink-0"
                />
                <AlertTriangle
                  v-else-if="isError"
                  class="w-3.5 h-3.5 text-red-500 shrink-0"
                />
                <span class="font-medium text-[var(--text-primary)] truncate">
                  {{ prog.message }}
                </span>
              </div>
              <span
                v-if="isDownloading || isReady"
                class="font-mono-tech text-[11.5px] font-semibold text-[var(--accent)] shrink-0"
              >
                {{ prog.percent.toFixed(0) }}%
              </span>
            </div>

            <div
              v-if="isDownloading || isReady"
              class="w-full h-1.5 rounded-full bg-[var(--bg-canvas)] overflow-hidden"
            >
              <div
                class="h-full rounded-full transition-all duration-200"
                :class="isReady ? 'bg-emerald-500' : 'bg-[var(--accent)]'"
                :style="{ width: `${Math.max(4, Math.min(100, prog.percent))}%` }"
              />
            </div>

            <div
              v-if="(isDownloading || isReady) && (prog.downloaded_bytes > 0 || prog.node_name)"
              class="flex items-center justify-between text-[11px] text-[var(--text-muted)] font-mono-tech"
            >
              <span>{{ prog.node_name || "加速节点" }}</span>
              <span v-if="prog.total_bytes > 0">
                {{ formatBytes(prog.downloaded_bytes) }} / {{ formatBytes(prog.total_bytes) }}
              </span>
            </div>
          </div>
        </div>

        <!-- 底部双通道操作栏 -->
        <div
          class="px-5 py-4 border-t border-[var(--border-subtle)] bg-[var(--bg-canvas)]/50 space-y-2.5"
        >
          <div class="flex items-center gap-2.5">
            <!-- 主按钮：直接加速下载 / 立即安装 -->
            <button
              v-if="isReady"
              type="button"
              class="velo-press flex-1 h-10 px-4 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white text-[13px] font-semibold inline-flex items-center justify-center gap-2 transition-colors cursor-pointer"
              @click="handleInstallNow"
            >
              <Rocket class="w-4 h-4" />
              <span>立即安装并升级</span>
            </button>
            <button
              v-else-if="isDownloading"
              type="button"
              class="velo-press flex-1 h-10 px-4 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-hover)] border border-[var(--border-subtle)] text-[var(--text-primary)] text-[13px] font-medium inline-flex items-center justify-center gap-2 transition-colors cursor-pointer"
              @click="store.cancelUpdateDownload()"
            >
              <X class="w-4 h-4" />
              <span>取消下载</span>
            </button>
            <button
              v-else
              type="button"
              :disabled="isInstalling"
              class="velo-press flex-1 h-10 px-4 rounded-xl bg-[var(--accent)] hover:bg-[var(--accent-hover)] disabled:opacity-60 text-[var(--accent-fg)] text-[13px] font-semibold inline-flex items-center justify-center gap-2 transition-colors cursor-pointer"
              @click="handleDirectDownload"
            >
              <Download class="w-4 h-4" />
              <span>{{ isError ? "重新加速下载" : "直接下载更新" }}</span>
            </button>

            <!-- 副按钮：前往 GitHub 下载 -->
            <button
              type="button"
              class="velo-press h-10 px-4 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-hover)] border border-[var(--border-subtle)] text-[var(--text-primary)] text-[12.5px] font-medium inline-flex items-center justify-center gap-1.5 transition-colors cursor-pointer shrink-0"
              @click="handleOpenGithub"
            >
              <ExternalLink class="w-3.5 h-3.5 text-[var(--accent)]" />
              <span>前往 GitHub 更新</span>
            </button>
          </div>

          <div class="flex items-center justify-between text-[11.5px] text-[var(--text-muted)] pt-0.5">
            <button
              type="button"
              class="hover:text-[var(--text-primary)] transition-colors cursor-pointer"
              @click="store.ignoreCurrentUpdate()"
            >
              忽略 v{{ info.latest_version }}
            </button>
            <button
              type="button"
              class="hover:text-[var(--text-primary)] transition-colors cursor-pointer"
              @click="handleClose"
            >
              稍后提醒
            </button>
          </div>
        </div>
      </div>
    </div>
  </Transition>
</template>
