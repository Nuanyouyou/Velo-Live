<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Check,
  CheckCircle2,
  Cpu,
  Download,
  FolderOpen,
  HardDrive,
  Loader2,
  Monitor,
  Sparkles,
  X,
  AlertTriangle,
  ArrowRight,
  ArrowLeft,
  Link2,
  ShieldCheck,
} from "lucide-vue-next";
import { useAppStore } from "../stores/app";
import { api, tauriBridge } from "../api/client";
import type {
  EnginePackInfo,
  GpuAdapterInfo,
  InstallProgress,
  ReleaseManifest,
  SetupScanResponse,
} from "../types";

const store = useAppStore();
const dialogRef = ref<HTMLDialogElement | null>(null);

const step = ref<1 | 2 | 3>(1);
const scanData = ref<SetupScanResponse | null>(null);
const scanLoading = ref(false);
const manifest = ref<ReleaseManifest | null>(null);
const manifestLoading = ref(false);

const selectedPackId = ref<"standard_dml" | "vs_nv" | "no_vs">("standard_dml");
const targetDir = ref("D:\\VeloEngine\\mpv_PlayKit");
const targetFreeMb = ref(0);
const useMirror = ref(true);
const applyRecommended = ref(true);

const linkingPath = ref("");
const linkError = ref("");
const installError = ref("");

let statusPollTimer: number | null = null;

const doctor = computed(() => scanData.value?.doctor || store.doctor);
const primaryGpu = computed<GpuAdapterInfo | null>(() => {
  const gpus = doctor.value?.gpus || [];
  if (!gpus.length) return null;
  return gpus.find((g) => g.index === doctor.value?.gpu_index) || gpus[0];
});

const selectedPack = computed<EnginePackInfo | null>(() => {
  const packs = manifest.value?.packs || [];
  return packs.find((p) => p.id === selectedPackId.value) || packs[0] || null;
});

const isDiskEnough = computed(() => {
  if (!selectedPack.value || targetFreeMb.value <= 0) return true;
  return targetFreeMb.value >= selectedPack.value.required_free_mb;
});

const progress = computed<InstallProgress>(() => {
  return (
    store.setupProgress || {
      stage: "idle",
      pack_id: selectedPackId.value,
      target_dir: targetDir.value,
      percent: 0,
      downloaded_bytes: 0,
      total_bytes: 0,
      speed_mbps: 0,
      current_file: "",
      file_index: 0,
      file_count: 0,
      message: "准备开始安装...",
      error: "",
      mpv_path: "",
    }
  );
});

const isInstalling = computed(() =>
  ["downloading", "extracting", "verifying"].includes(progress.value.stage)
);

const isInstallDone = computed(() => progress.value.stage === "done");

function vendorBadgeClass(vendor: string): string {
  if (vendor === "nvidia") return "bg-emerald-500/15 text-emerald-500 border-emerald-500/25";
  if (vendor === "amd") return "bg-orange-500/15 text-orange-500 border-orange-500/25";
  if (vendor === "intel") return "bg-sky-500/15 text-sky-500 border-sky-500/25";
  return "bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] border-[var(--border-subtle)]";
}

function vendorName(vendor: string): string {
  if (vendor === "nvidia") return "NVIDIA";
  if (vendor === "amd") return "AMD";
  if (vendor === "intel") return "Intel";
  return "通用";
}

function tierName(tier: string): string {
  if (tier === "high") return "高性能独显";
  if (tier === "mid") return "主流独显";
  if (tier === "entry") return "入门独显";
  return "集成核显";
}

function formatGb(mb: number): string {
  if (!mb || mb <= 0) return "未知";
  return `${(mb / 1024).toFixed(1)} GB`;
}

function formatBytesMb(bytes: number): string {
  if (!bytes || bytes <= 0) return "0 MB";
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

async function refreshDiskSpace(pathStr: string) {
  if (!pathStr.trim()) return;
  try {
    const res = await api.setupDiskSpace(pathStr);
    targetFreeMb.value = res.free_mb || 0;
  } catch {
    targetFreeMb.value = 0;
  }
}

async function loadWizardData() {
  scanLoading.value = true;
  linkError.value = "";
  installError.value = "";
  try {
    const scan = await api.setupScan();
    scanData.value = scan;
    store.doctor = scan.doctor;
    targetDir.value = scan.default_install_dir;
    targetFreeMb.value = scan.default_drive_free_mb;
    selectedPackId.value = scan.doctor.recommended_pack || "standard_dml";
  } catch (err) {
    linkError.value = err instanceof Error ? err.message : String(err);
  } finally {
    scanLoading.value = false;
  }

  manifestLoading.value = true;
  try {
    manifest.value = await api.setupReleases();
  } catch {
    manifest.value = null;
  } finally {
    manifestLoading.value = false;
  }
}

watch(
  () => store.setupWizardOpen,
  async (opened) => {
    await nextTick();
    const dlg = dialogRef.value;
    if (opened) {
      step.value = 1;
      if (dlg && !dlg.open) {
        dlg.showModal();
      }
      await loadWizardData();
    } else {
      stopStatusPolling();
      if (dlg && dlg.open) {
        dlg.close();
      }
    }
  },
  { immediate: true }
);

function stopStatusPolling() {
  if (statusPollTimer !== null) {
    window.clearInterval(statusPollTimer);
    statusPollTimer = null;
  }
}

function startStatusPolling() {
  stopStatusPolling();
  statusPollTimer = window.setInterval(async () => {
    try {
      const st = await api.setupStatus();
      store.setupProgress = st;
      if (["done", "error", "cancelled"].includes(st.stage)) {
        stopStatusPolling();
        if (st.stage === "done") {
          store.config = await api.getConfig();
          await store.runDoctor();
          scanData.value = await api.setupScan();
        }
      }
    } catch {
      // ignore transient
    }
  }, 600);
}

async function closeWizard() {
  if (isInstalling.value) {
    return;
  }
  store.setupWizardOpen = false;
}

function onDialogCancel(e: Event) {
  if (isInstalling.value) {
    e.preventDefault();
    return;
  }
  store.setupWizardOpen = false;
}

async function linkExistingMpv(pathStr: string) {
  linkingPath.value = pathStr;
  linkError.value = "";
  try {
    const res = await api.setupLinkMpv(pathStr, applyRecommended.value);
    store.config = res.config;
    store.doctor = res.doctor;
    store.showToast(
      `已关联 MPV 核心，当前推荐：${res.doctor.active_backend_label}`,
      3000
    );
    store.setupWizardOpen = false;
  } catch (err) {
    linkError.value = err instanceof Error ? err.message : String(err);
  } finally {
    linkingPath.value = "";
  }
}

async function pickExistingMpvExe() {
  if (!tauriBridge.isTauri()) return;
  const selected = await open({
    multiple: false,
    filters: [{ name: "MPV 可执行文件", extensions: ["exe"] }],
  });
  if (typeof selected === "string" && selected) {
    await linkExistingMpv(selected);
  }
}

async function pickInstallDir() {
  if (!tauriBridge.isTauri()) return;
  const selected = await open({
    directory: true,
    multiple: false,
    title: "选择引擎安装目录（建议选择 D 盘等非系统盘）",
  });
  if (typeof selected === "string" && selected) {
    const trimmed = selected.replace(/[\\/]+$/, "");
    targetDir.value = trimmed.toLowerCase().endsWith("mpv_playkit")
      ? trimmed
      : `${trimmed}\\mpv_PlayKit`;
    await refreshDiskSpace(targetDir.value);
  }
}

async function beginInstall() {
  installError.value = "";
  step.value = 3;
  store.setupProgress = {
    stage: "downloading",
    pack_id: selectedPackId.value,
    target_dir: targetDir.value,
    percent: 1,
    downloaded_bytes: 0,
    total_bytes: 0,
    speed_mbps: 0,
    current_file: "",
    file_index: 0,
    file_count: selectedPack.value?.files.length || 1,
    message: "正在初始化安装任务...",
    error: "",
    mpv_path: "",
  };

  try {
    await api.setupStartInstall({
      pack_id: selectedPackId.value,
      target_dir: targetDir.value,
      use_mirror: useMirror.value,
      apply_recommended_engine: applyRecommended.value,
    });
    startStatusPolling();
  } catch (err) {
    installError.value = err instanceof Error ? err.message : String(err);
    store.setupProgress = {
      ...progress.value,
      stage: "error",
      error: installError.value,
      message: "启动安装任务失败",
    };
  }
}

async function cancelInstall() {
  try {
    await api.setupCancel();
  } catch {
    // ignore
  }
}

function goToStep2(presetPackId?: "standard_dml" | "vs_nv" | "no_vs") {
  if (presetPackId) {
    selectedPackId.value = presetPackId;
  }
  step.value = 2;
}

function finishWizard() {
  store.setupWizardOpen = false;
  store.showToast("流帧直播 · Velo Live 播放引擎已就绪，开始畅享高刷直播！", 3000);
}

onBeforeUnmount(() => {
  stopStatusPolling();
});
</script>

<template>
  <dialog
    ref="dialogRef"
    aria-labelledby="setup-wizard-title"
    class="velo-setup-dialog m-auto p-0 bg-transparent backdrop:bg-black/65 backdrop:backdrop-blur-sm max-w-[680px] w-[calc(100%-32px)] overflow-visible"
    @cancel="onDialogCancel"
  >
    <div
      class="theme-surface rounded-2xl bg-[var(--bg-surface)] text-[var(--text-primary)] border border-[var(--border-strong)] shadow-2xl overflow-hidden flex flex-col max-h-[86vh]"
    >
      <!-- 顶部引导栏 -->
      <header class="px-6 py-4 bg-[var(--bg-chrome)] border-b border-[var(--border-subtle)] flex items-center justify-between gap-4 shrink-0">
        <div class="flex items-center gap-3 min-w-0">
          <div class="w-9 h-9 rounded-xl bg-[var(--accent-soft)] border border-[var(--accent-border)] text-[var(--accent)] flex items-center justify-center shrink-0">
            <Sparkles class="w-4.5 h-4.5" />
          </div>
          <div class="min-w-0">
            <h2 id="setup-wizard-title" class="font-display text-[15px] font-semibold text-[var(--text-primary)] truncate">
              流帧直播 · Velo Live 引擎配置与多显卡自适应向导
            </h2>
            <p class="text-[11.5px] text-[var(--text-muted)] mt-0.5 truncate">
              支持自动匹配 120fps AI 补帧，也支持「不安装补帧」纯净聚合轻量模式
            </p>
          </div>
        </div>

        <button
          v-if="!isInstalling"
          type="button"
          title="关闭向导"
          aria-label="关闭向导"
          class="w-7 h-7 rounded-lg hover:bg-[var(--bg-hover)] text-[var(--text-muted)] hover:text-[var(--text-primary)] flex items-center justify-center transition-colors cursor-pointer shrink-0"
          @click="closeWizard"
        >
          <X class="w-4 h-4" />
        </button>
      </header>

      <!-- 三步进度指示器 -->
      <div class="px-6 py-2.5 bg-[var(--bg-canvas)] border-b border-[var(--border-subtle)] flex items-center gap-2 text-[11.5px] shrink-0">
        <div
          v-for="(label, idx) in ['1. 显卡体检', '2. 方案与目录', '3. 自动部署']"
          :key="label"
          class="flex items-center gap-2"
        >
          <span
            class="px-2.5 py-1 rounded-lg font-medium transition-colors"
            :class="
              step === idx + 1
                ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                : step > idx + 1
                  ? 'text-emerald-500'
                  : 'text-[var(--text-muted)]'
            "
          >
            {{ label }}
          </span>
          <span v-if="idx < 2" class="text-[var(--border-strong)]">/</span>
        </div>
      </div>

      <!-- 主体滚动区 -->
      <div class="velo-scroll-region flex-1 overflow-y-auto px-6 py-5 space-y-4">
        <!-- ================= Step 1: 硬件体检与已有引擎扫描 ================= -->
        <template v-if="step === 1">
          <div v-if="scanLoading && !doctor" class="py-12 flex flex-col items-center gap-2.5 text-xs text-[var(--text-muted)]">
            <Loader2 class="w-6 h-6 text-[var(--accent)] animate-spin" />
            <span>正在通过 Windows DXGI 探测显卡与显示器参数...</span>
          </div>

          <template v-else-if="doctor">
            <!-- 本机显卡识别卡片 -->
            <section class="p-4 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] space-y-3">
              <div class="flex items-center justify-between gap-2">
                <div class="flex items-center gap-2 text-[12.5px] font-semibold text-[var(--text-primary)]">
                  <Cpu class="w-4 h-4 text-[var(--accent)]" />
                  <span>检测到本机显卡（{{ doctor.gpus.length || 1 }} 块）</span>
                </div>
                <span class="inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-[11px] font-mono-tech text-[var(--text-secondary)]">
                  <Monitor class="w-3 h-3 text-[var(--accent)]" />
                  主屏 {{ doctor.display_hz }} Hz
                </span>
              </div>

              <div class="space-y-2">
                <div
                  v-for="gpu in doctor.gpus"
                  :key="`${gpu.index}-${gpu.device_id}`"
                  class="px-3 py-2.5 rounded-xl border flex items-center justify-between gap-3"
                  :class="
                    primaryGpu && gpu.index === primaryGpu.index
                      ? 'bg-[var(--accent-soft)]/50 border-[var(--accent-border)]'
                      : 'bg-[var(--bg-surface)] border-[var(--border-subtle)]'
                  "
                >
                  <div class="min-w-0">
                    <div class="flex items-center gap-2 flex-wrap">
                      <span
                        class="px-1.5 py-0.5 rounded-md border text-[10.5px] font-semibold"
                        :class="vendorBadgeClass(gpu.vendor)"
                      >
                        {{ vendorName(gpu.vendor) }}
                      </span>
                      <span class="text-[12.5px] font-medium text-[var(--text-primary)] truncate">
                        {{ gpu.name }}
                      </span>
                      <span
                        v-if="primaryGpu && gpu.index === primaryGpu.index"
                        class="px-1.5 py-0.5 rounded-md bg-[var(--accent)] text-white text-[10px] font-medium"
                      >
                        首选推理卡
                      </span>
                    </div>
                    <div class="text-[11px] text-[var(--text-muted)] font-mono-tech mt-1">
                      {{ tierName(gpu.tier) }} · {{ gpu.vram_mb }} MiB 专享显存
                      <template v-if="gpu.supports_cuda_trt"> · 支持 TensorRT</template>
                      <template v-if="gpu.supports_rtx_vsr"> · 支持 RTX VSR</template>
                      <template v-if="gpu.supports_directml"> · 支持 DirectML</template>
                    </div>
                  </div>
                </div>
              </div>
            </section>

            <!-- 已发现的本地 mpv.exe（一键免下载关联） -->
            <section
              v-if="doctor.detected_mpv_candidates.length"
              class="p-4 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] space-y-2.5"
            >
              <div class="flex items-center justify-between">
                <div class="flex items-center gap-2 text-[12.5px] font-semibold text-[var(--text-primary)]">
                  <Link2 class="w-4 h-4 text-emerald-500" />
                  <span>发现本机已安装的 MPV 核心（无需重复下载）</span>
                </div>
              </div>
              <div class="space-y-1.5">
                <div
                  v-for="cand in doctor.detected_mpv_candidates"
                  :key="cand"
                  class="px-3 py-2 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] flex items-center justify-between gap-3"
                >
                  <span class="text-[11.5px] font-mono-tech text-[var(--text-primary)] truncate" :title="cand">
                    {{ cand }}
                  </span>
                  <button
                    type="button"
                    :disabled="Boolean(linkingPath)"
                    class="velo-press h-7 px-3 rounded-lg bg-emerald-500 hover:bg-emerald-600 text-white text-[11.5px] font-medium shrink-0 flex items-center gap-1 cursor-pointer disabled:opacity-50"
                    @click="linkExistingMpv(cand)"
                  >
                    <Loader2 v-if="linkingPath === cand" class="w-3 h-3 animate-spin" />
                    <Check v-else class="w-3 h-3" />
                    <span>立即使用</span>
                  </button>
                </div>
              </div>
            </section>

            <!-- 未发现本地 MPV 时的温馨提示 -->
            <div
              v-else
              class="p-3.5 rounded-xl bg-amber-500/10 border border-amber-500/25 text-[12px] text-[var(--text-primary)] flex items-start gap-2.5"
            >
              <AlertTriangle class="w-4 h-4 text-amber-500 shrink-0 mt-0.5" />
              <div class="leading-relaxed">
                未在本机常见目录检测到 <code class="font-mono-tech">mpv.exe</code>。点击右下角「在线一键部署引擎」即可自动下载并配置适配您显卡的
                <code class="font-mono-tech">mpv_PlayKit</code>，全程免手动解压且不占用 C 盘空间。
              </div>
            </div>

            <div
              v-if="linkError"
              class="p-3 rounded-xl bg-red-500/10 border border-red-500/25 text-xs text-red-400"
            >
              {{ linkError }}
            </div>
          </template>
        </template>

        <!-- ================= Step 2: 选择引擎方案与安装目录 ================= -->
        <template v-else-if="step === 2">
          <div v-if="manifestLoading && !manifest" class="py-10 flex flex-col items-center gap-2 text-xs text-[var(--text-muted)]">
            <Loader2 class="w-5 h-5 text-[var(--accent)] animate-spin" />
            <span>正在获取 hooke007/mpv_PlayKit 最新版本清单...</span>
          </div>

          <template v-else-if="manifest">
            <div class="flex items-center justify-between text-[11.5px] text-[var(--text-muted)]">
              <span>选择安装方案（可按需开启补帧，或选择不安装补帧）</span>
              <span class="font-mono-tech">
                发行版 {{ manifest.tag }}
              </span>
            </div>

            <div class="space-y-2.5">
              <label
                v-for="pack in manifest.packs"
                :key="pack.id"
                class="block p-3.5 rounded-xl border transition-all cursor-pointer"
                :class="
                  selectedPackId === pack.id
                    ? 'bg-[var(--accent-soft)] border-[var(--accent)]'
                    : 'bg-[var(--bg-canvas)] border-[var(--border-subtle)] hover:border-[var(--border-strong)]'
                "
              >
                <div class="flex items-start gap-2.5">
                  <input
                    v-model="selectedPackId"
                    type="radio"
                    :value="pack.id"
                    class="mt-1 shrink-0"
                  />
                  <div class="min-w-0 flex-1">
                    <div class="flex items-center justify-between gap-2 flex-wrap">
                      <div class="flex items-center gap-2 flex-wrap">
                        <span class="text-[13px] font-semibold text-[var(--text-primary)]">
                          {{ pack.name }}
                        </span>
                        <span
                          v-if="doctor?.recommended_pack === pack.id"
                          class="px-1.5 py-0.5 rounded-md bg-[var(--accent)] text-white text-[10px] font-medium"
                        >
                          为您显卡推荐
                        </span>
                        <span
                          v-else
                          class="px-1.5 py-0.5 rounded-md bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] text-[10px]"
                        >
                          {{ pack.badge }}
                        </span>
                      </div>
                      <span class="text-[11.5px] font-mono-tech text-[var(--text-secondary)] shrink-0">
                        约 {{ pack.size_mb >= 1024 ? `${(pack.size_mb / 1024).toFixed(2)} GB` : `${pack.size_mb} MB` }}
                      </span>
                    </div>
                    <ul class="mt-1.5 space-y-0.5 text-[11px] text-[var(--text-muted)] leading-relaxed">
                      <li v-for="feat in pack.features" :key="feat">· {{ feat }}</li>
                    </ul>
                  </div>
                </div>
              </label>
            </div>

            <!-- 安装目录选择（默认非 C 盘，实时展示剩余空间） -->
            <section class="p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] space-y-2.5">
              <div class="flex items-center justify-between text-[12px]">
                <label for="setup-target-dir" class="font-medium text-[var(--text-primary)] flex items-center gap-1.5">
                  <HardDrive class="w-3.5 h-3.5 text-[var(--accent)]" />
                  <span>安装目录（不占用 C 盘，可自由修改）</span>
                </label>
                <span
                  class="font-mono-tech text-[11px]"
                  :class="isDiskEnough ? 'text-[var(--text-muted)]' : 'text-red-500 font-medium'"
                >
                  目标盘可用 {{ formatGb(targetFreeMb) }}
                </span>
              </div>
              <div class="flex gap-2">
                <input
                  id="setup-target-dir"
                  v-model="targetDir"
                  type="text"
                  class="flex-1 h-8.5 px-3 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-xs font-mono-tech text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)]"
                  @blur="refreshDiskSpace(targetDir)"
                />
                <button
                  type="button"
                  class="velo-press h-8.5 px-3 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-active)] border border-[var(--border-subtle)] text-xs font-medium text-[var(--text-primary)] flex items-center gap-1.5 cursor-pointer shrink-0"
                  @click="pickInstallDir"
                >
                  <FolderOpen class="w-3.5 h-3.5" />
                  <span>浏览</span>
                </button>
              </div>
              <div v-if="!isDiskEnough && selectedPack" class="text-[11px] text-red-500">
                该方案建议预留至少 {{ formatGb(selectedPack.required_free_mb) }} 可用空间，请更换空间更充足的盘符。
              </div>

              <div class="pt-2 border-t border-[var(--border-subtle)] flex flex-col sm:flex-row sm:items-center justify-between gap-2 text-[11.5px]">
                <label class="inline-flex items-center gap-2 text-[var(--text-secondary)] cursor-pointer select-none">
                  <input v-model="useMirror" type="checkbox" />
                  <span>启用国内 GitHub 加速镜像（下载更快）</span>
                </label>
                <label class="inline-flex items-center gap-2 text-[var(--text-secondary)] cursor-pointer select-none">
                  <input v-model="applyRecommended" type="checkbox" />
                  <span>{{ selectedPackId === "no_vs" ? "完成后设为「原画直出」纯净播放模式" : "完成后自动应用最佳补帧模式" }}</span>
                </label>
              </div>
            </section>
          </template>
        </template>

        <!-- ================= Step 3: 自动下载、静默解压与体检 ================= -->
        <template v-else>
          <section class="p-5 rounded-2xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] space-y-4">
            <div class="flex items-center justify-between gap-3">
              <div class="flex items-center gap-2.5 min-w-0">
                <CheckCircle2 v-if="isInstallDone" class="w-5 h-5 text-emerald-500 shrink-0" />
                <AlertTriangle
                  v-else-if="progress.stage === 'error' || progress.stage === 'cancelled'"
                  class="w-5 h-5 text-amber-500 shrink-0"
                />
                <Loader2 v-else class="w-5 h-5 text-[var(--accent)] animate-spin shrink-0" />
                <div class="min-w-0">
                  <div class="text-[13.5px] font-semibold text-[var(--text-primary)]">
                    {{
                      isInstallDone
                        ? "播放引擎部署完成"
                        : progress.stage === "extracting"
                          ? "正在静默解压部署..."
                          : progress.stage === "verifying"
                            ? "正在校验显卡与插件环境..."
                            : progress.stage === "error"
                              ? "安装遇到问题"
                              : progress.stage === "cancelled"
                                ? "安装已取消"
                                : "正在下载播放引擎..."
                    }}
                  </div>
                  <div role="status" aria-live="polite" class="text-[11.5px] text-[var(--text-muted)] mt-0.5 truncate">
                    {{ progress.message }}
                  </div>
                </div>
              </div>
              <span class="font-mono-tech text-[14px] font-semibold text-[var(--accent)] tabular-nums shrink-0">
                {{ Math.round(progress.percent) }}%
              </span>
            </div>

            <!-- 语义化原生 <progress> 进度条（下载与解压均实时呈现精确百分比） -->
            <progress
              class="velo-progress w-full h-2.5 block"
              max="100"
              :value="Math.max(0, Math.min(100, progress.percent))"
              aria-label="引擎安装进度"
            />

            <div class="flex flex-wrap items-center justify-between gap-2 text-[11px] font-mono-tech text-[var(--text-muted)]">
              <span>
                <template v-if="progress.total_bytes > 0">
                  {{ formatBytesMb(progress.downloaded_bytes) }} / {{ formatBytesMb(progress.total_bytes) }}
                </template>
                <template v-else>{{ progress.current_file || selectedPack?.name }}</template>
              </span>
              <span v-if="progress.speed_mbps > 0">{{ progress.speed_mbps.toFixed(1) }} MB/s</span>
            </div>

            <div
              v-if="progress.error || installError"
              class="p-3 rounded-xl bg-red-500/10 border border-red-500/25 text-[11.5px] text-red-400 leading-relaxed space-y-1"
            >
              <div>{{ progress.error || installError }}</div>
              <div class="text-[11px] text-[var(--text-muted)]">
                提示：已下载的分片缓存会安全保留在目标目录中，直接点击下方「继续重试（断点续传）」即可无缝续传，无需重新下载。
              </div>
            </div>

            <div
              v-if="isInstallDone && doctor"
              class="p-3.5 rounded-xl bg-emerald-500/10 border border-emerald-500/25 space-y-1.5 text-[12px]"
            >
              <div class="flex items-center gap-1.5 font-medium text-emerald-500">
                <ShieldCheck class="w-4 h-4" />
                <span>环境校验通过 · 已自动适配您的显卡</span>
              </div>
              <div class="text-[11.5px] text-[var(--text-secondary)] font-mono-tech break-all">
                路径：{{ progress.mpv_path || doctor.mpv_path }}
              </div>
              <div class="text-[11.5px] text-[var(--text-secondary)]">
                推理后端：<strong class="text-[var(--text-primary)]">{{ selectedPackId === "no_vs" ? "纯净硬解直出（无补帧）" : doctor.active_backend_label }}</strong>
                · 当前默认模式：<strong class="text-[var(--text-primary)]">{{ selectedPackId === "no_vs" ? "原画直出" : doctor.recommended_engine.toUpperCase() }}</strong>
              </div>
            </div>
          </section>
        </template>
      </div>

      <!-- 底部操作栏 -->
      <footer class="px-6 py-3.5 bg-[var(--bg-chrome)] border-t border-[var(--border-subtle)] flex items-center justify-between gap-3 shrink-0">
        <template v-if="step === 1">
          <button
            type="button"
            class="velo-press h-8.5 px-3.5 rounded-xl bg-[var(--bg-surface)] hover:bg-[var(--bg-surface-alt)] border border-[var(--border-subtle)] text-xs font-medium text-[var(--text-primary)] flex items-center gap-1.5 cursor-pointer"
            @click="pickExistingMpvExe"
          >
            <FolderOpen class="w-3.5 h-3.5" />
            <span>手动选择本地 mpv.exe</span>
          </button>

          <div class="flex items-center gap-2 flex-wrap justify-end">
            <button
              v-if="doctor?.mpv_found"
              type="button"
              class="velo-press h-8.5 px-3 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-active)] text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
              @click="closeWizard"
            >
              保持当前配置
            </button>
            <button
              type="button"
              title="仅安装约 47 MB 纯净 MPV 播放器，不下载任何 AI 补帧模型"
              class="velo-press h-8.5 px-3.5 rounded-xl bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-active)] border border-[var(--border-subtle)] text-xs font-medium text-[var(--text-primary)] cursor-pointer"
              @click="goToStep2('no_vs')"
            >
              仅看直播（不装补帧）
            </button>
            <button
              type="button"
              class="velo-press h-8.5 px-4 rounded-xl bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white text-xs font-medium flex items-center gap-1.5 cursor-pointer"
              @click="goToStep2()"
            >
              <Download class="w-3.5 h-3.5" />
              <span>在线一键部署引擎</span>
              <ArrowRight class="w-3.5 h-3.5" />
            </button>
          </div>
        </template>

        <template v-else-if="step === 2">
          <button
            type="button"
            class="velo-press h-8.5 px-3.5 rounded-xl bg-[var(--bg-surface)] hover:bg-[var(--bg-surface-alt)] border border-[var(--border-subtle)] text-xs font-medium text-[var(--text-primary)] flex items-center gap-1.5 cursor-pointer"
            @click="step = 1"
          >
            <ArrowLeft class="w-3.5 h-3.5" />
            <span>返回上一步</span>
          </button>

          <button
            type="button"
            :disabled="!selectedPack || !targetDir.trim() || !isDiskEnough"
            class="velo-press h-8.5 px-4 rounded-xl bg-[var(--accent)] hover:bg-[var(--accent-hover)] disabled:opacity-45 text-white text-xs font-medium flex items-center gap-1.5 cursor-pointer"
            @click="beginInstall"
          >
            <Download class="w-3.5 h-3.5" />
            <span>开始自动下载并安装</span>
          </button>
        </template>

        <template v-else>
          <button
            v-if="isInstalling"
            type="button"
            class="velo-press h-8.5 px-3.5 rounded-xl bg-[var(--bg-surface)] hover:bg-red-500/10 border border-[var(--border-subtle)] hover:border-red-500/30 text-xs font-medium text-[var(--text-secondary)] hover:text-red-500 cursor-pointer"
            @click="cancelInstall"
          >
            取消安装
          </button>
          <div v-else-if="!isInstallDone" class="flex items-center gap-2">
            <button
              type="button"
              class="velo-press h-8.5 px-3.5 rounded-xl bg-[var(--bg-surface)] hover:bg-[var(--bg-surface-alt)] border border-[var(--border-subtle)] text-xs font-medium text-[var(--text-primary)] flex items-center gap-1.5 cursor-pointer"
              @click="step = 2"
            >
              <ArrowLeft class="w-3.5 h-3.5" />
              <span>切换方案 / 目录</span>
            </button>
            <button
              type="button"
              class="velo-press h-8.5 px-4 rounded-xl bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white text-xs font-medium flex items-center gap-1.5 cursor-pointer"
              @click="beginInstall"
            >
              <Download class="w-3.5 h-3.5" />
              <span>继续重试（断点续传）</span>
            </button>
          </div>
          <span v-else class="text-[11.5px] text-[var(--text-muted)]">
            后续可随时在「设置 → 播放与补帧」切换补帧后端
          </span>

          <button
            v-if="isInstallDone"
            type="button"
            class="velo-press h-8.5 px-4 rounded-xl bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-white text-xs font-medium flex items-center gap-1.5 cursor-pointer"
            @click="finishWizard"
          >
            <Check class="w-3.5 h-3.5" />
            <span>完成并开始看直播</span>
          </button>
        </template>
      </footer>
    </div>
  </dialog>
</template>

<style scoped>
.velo-setup-dialog::backdrop {
  background: rgba(0, 0, 0, 0.62);
  backdrop-filter: blur(4px);
}

/* 遵循 Modern Web Guidance 的原生 <progress> 样式定制（含不确定状态滑块动画） */
.velo-progress {
  appearance: none;
  border: 0 solid;
  border-radius: 9999px;
  background: var(--nav-track);
  overflow: clip;
  container-type: inline-size;
  --progress-bar-indeterminate-size: 32%;
  --progress-bar-indeterminate-animation-duration: 1.4s;
}

@media (prefers-reduced-motion: reduce) {
  .velo-progress {
    --progress-bar-indeterminate-animation-duration: 8s;
  }
}

.velo-progress::-webkit-progress-bar {
  background: transparent;
}

.velo-progress::-webkit-progress-value {
  background: var(--accent);
  border-radius: 9999px;
  transition: inline-size 0.25s ease-out;
  animation: var(--progress-bar-animation, revert-rule);
}

.velo-progress::-moz-progress-bar {
  background: var(--accent);
  border-radius: 9999px;
  transition: inline-size 0.25s ease-out;
  animation: var(--progress-bar-animation, revert-rule);
}

.velo-progress:indeterminate {
  --progress-bar-animation: velo-progress-indeterminate
    var(--progress-bar-indeterminate-animation-duration) infinite linear;
}

@keyframes velo-progress-indeterminate {
  from,
  to {
    inline-size: var(--progress-bar-indeterminate-size);
    margin-right: auto;
  }
  from {
    translate: -100%;
  }
  to {
    translate: 100cqi;
  }
}
</style>
