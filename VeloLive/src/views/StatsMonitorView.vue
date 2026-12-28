<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { Activity, X } from "lucide-vue-next";
import { tauriBridge, waitForBackend } from "../api/client";
import { ENGINE_OPTIONS, type PlayerTelemetry } from "../types";

const tel = ref<PlayerTelemetry>({
  state: "idle",
  room_id: "",
  engine: "drba",
  quality: "best",
  line_name: "",
  quality_label: "",
  src_fps: 0,
  out_fps: 0,
  display_fps: 0,
  width: 0,
  height: 0,
  bitrate_mbps: 0,
  dropped_frames: 0,
  decoder_dropped: 0,
  cache_sec: 0,
  avsync_ms: 0,
  video_codec: "",
  pixel_format: "",
  hwdec: "",
  colormatrix: "",
  audio_info: "",
  volume: 100,
  muted: false,
  paused: false,
});

const fpsHistory = ref<number[]>([]);

const engineName = computed(() => {
  const base = ENGINE_OPTIONS.find((o) => o.id === tel.value.engine)?.name || tel.value.engine;
  return tel.value.vsr_stacked ? `${base} + RTX VSR` : base;
});

const resolutionText = computed(() => {
  if (!tel.value.width || !tel.value.height) return "检测中...";
  return `${tel.value.width} × ${tel.value.height}`;
});

const decodePipelineText = computed(() => {
  const be = String(tel.value.gpu_backend || "").toLowerCase();
  const decLabel =
    tel.value.hwdec && tel.value.hwdec !== "no"
      ? `硬解 (${tel.value.hwdec})`
      : "CPU 解码";
  const vsrSuffix = tel.value.vsr_stacked ? " + RTX VSR" : "";
  if (be === "trt") return `${decLabel} + TensorRT GPU 光流${vsrSuffix}`;
  if (be === "dml") return `${decLabel} + DirectML GPU 光流${vsrSuffix}`;
  if (be === "vulkan") return `${decLabel} + Vulkan GPU 光流${vsrSuffix}`;
  if (be === "svp") return `${decLabel} + SVPflow OpenCL 光流${vsrSuffix}`;
  if (be === "mvt") return `${decLabel} + MVTools 高精光流${vsrSuffix}`;
  if (be === "vsr" || tel.value.engine === "vsr") {
    return "D3D11 硬解 + NVIDIA RTX VSR";
  }
  if (["drba", "drba_lite", "rife"].includes(String(tel.value.engine))) {
    return `${decLabel} + AI 光流补帧${vsrSuffix}`;
  }
  return tel.value.hwdec && tel.value.hwdec !== "no" ? `硬解 (${tel.value.hwdec})` : "软件解码";
});

const lineAndQualityText = computed(() => {
  const parts = [tel.value.line_name, tel.value.quality_label || tel.value.quality].filter(Boolean);
  return parts.join(" · ") || "自动最优";
});

const sparklinePoints = computed(() => {
  const arr = fpsHistory.value;
  if (arr.length < 2) return "";
  const w = 112;
  const h = 28;
  const maxVal = Math.max(125, ...arr);
  const minVal = Math.max(0, Math.min(...arr) - 10);
  const span = Math.max(10, maxVal - minVal);
  return arr
    .map((v, i) => {
      const x = (i / (arr.length - 1)) * w;
      const y = h - ((v - minVal) / span) * (h - 4) - 2;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
});

async function closeMonitor() {
  await tauriBridge.setStatsMonitorVisible(false);
}

function onKeyDown(e: KeyboardEvent) {
  if (e.ctrlKey || e.altKey || e.metaKey) return;
  const key = e.key.toLowerCase();
  if (key === "i" || e.key === "Escape") {
    e.preventDefault();
    closeMonitor();
  }
}

onMounted(async () => {
  document.documentElement.classList.add("hud-mode");
  window.addEventListener("keydown", onKeyDown);
  try {
    const info = await waitForBackend();
    const ws = new WebSocket(info.wsUrl);
    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(ev.data);
        if (msg.type === "player.telemetry") {
          const data = msg.data as PlayerTelemetry;
          tel.value = data;
          if (data.out_fps > 0) {
            fpsHistory.value.push(data.out_fps);
            if (fpsHistory.value.length > 26) {
              fpsHistory.value.shift();
            }
          }
        }
      } catch {
        // ignore
      }
    };
  } catch {
    // ignore
  }
});
onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeyDown);
});
</script>

<template>
  <div
    class="w-full h-full p-1 bg-transparent select-none"
    style="color-scheme: only dark; color: #f4f0e8;"
  >
    <div
      class="popover-enter w-full rounded-2xl bg-[#151310]/58 backdrop-blur-md border border-[#f4f0e8]/[0.20] shadow-[0_12px_32px_rgba(0,0,0,0.42)] overflow-hidden"
      style="text-shadow: 0 1px 2px rgba(0, 0, 0, 0.72);"
    >
      <!-- 顶部标题栏 -->
      <div class="px-3.5 py-2.5 border-b border-[#f4f0e8]/[0.12] flex items-center justify-between">
        <div class="flex items-center gap-2">
          <span class="w-1.5 h-1.5 rounded-full bg-emerald-400 shadow-[0_0_6px_rgba(52,211,153,0.9)]" />
          <Activity class="w-3.5 h-3.5 text-[#f0a858]" />
          <span class="text-[12px] font-semibold tracking-tight text-[#fffdf9]">视频画质监控</span>
        </div>
        <button
          type="button"
          title="关闭画质监控 (I)"
          class="w-6 h-6 rounded-md hover:bg-white/[0.16] text-zinc-200 hover:text-white flex items-center justify-center transition-colors cursor-pointer"
          @click="closeMonitor"
        >
          <X class="w-3.5 h-3.5" />
        </button>
      </div>

      <!-- 核心帧率 & 分辨率大读数 + 实时 FPS 曲线 -->
      <div class="px-3.5 py-2.5 border-b border-white/[0.10] flex items-center justify-between gap-2 bg-black/[0.10]">
        <div>
          <div class="text-[10px] uppercase tracking-wider text-zinc-300/85">实时输出帧率</div>
          <div class="flex items-baseline gap-1 mt-0.5">
            <span class="font-mono-tech text-[20px] font-semibold leading-none text-white">
              {{ tel.out_fps > 0 ? tel.out_fps.toFixed(1) : "--" }}
            </span>
            <span class="text-[11px] font-mono-tech text-emerald-300">FPS</span>
          </div>
          <div class="text-[11px] font-mono-tech text-zinc-200 mt-1">
            {{ resolutionText }}
          </div>
        </div>

        <!-- 实时帧率迷你曲线 -->
        <div class="flex flex-col items-end">
          <svg
            width="112"
            height="28"
            viewBox="0 0 112 28"
            class="overflow-visible"
            aria-hidden="true"
          >
            <line x1="0" y1="26" x2="112" y2="26" stroke="rgba(255,255,255,0.14)" stroke-width="1" />
            <polyline
              v-if="sparklinePoints"
              :points="sparklinePoints"
              fill="none"
              stroke="#f0a858"
              stroke-width="1.8"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
          <span class="text-[10px] font-mono-tech text-zinc-200/90 mt-1">
            {{ tel.src_fps > 0 ? `源 ${tel.src_fps.toFixed(1)} fps` : "等待帧率" }}
            <template v-if="tel.display_fps > 0"> · 屏 {{ Math.round(tel.display_fps) }}Hz</template>
          </span>
        </div>
      </div>

      <!-- 详细画质指标列表 -->
      <div class="px-3.5 py-2.5 space-y-1.5 text-[11.5px]">
        <div class="flex items-center justify-between gap-2">
          <span class="text-zinc-300/90 shrink-0">实时码率 / 缓冲</span>
          <span class="font-mono-tech text-white truncate">
            {{ tel.bitrate_mbps > 0 ? `${tel.bitrate_mbps.toFixed(2)} Mbps` : "--" }} · {{ tel.cache_sec.toFixed(1) }}s
          </span>
        </div>

        <div class="flex items-center justify-between gap-2">
          <span class="text-zinc-300/90 shrink-0">线路与清晰度</span>
          <span class="text-white truncate text-right">{{ lineAndQualityText }}</span>
        </div>

        <div class="flex items-center justify-between gap-2">
          <span class="text-zinc-300/90 shrink-0">补帧 / 增强模式</span>
          <span class="text-[#8cb8ff] font-medium truncate text-right">{{ engineName }}</span>
        </div>

        <div class="flex items-center justify-between gap-2">
          <span class="text-zinc-300/90 shrink-0">解码与渲染管线</span>
          <span class="text-zinc-100 truncate text-right">{{ decodePipelineText }}</span>
        </div>

        <div class="flex items-center justify-between gap-2">
          <span class="text-zinc-300/90 shrink-0">视频编码 / 像素</span>
          <span class="font-mono-tech text-zinc-100 truncate text-right">
            {{ tel.video_codec || "--" }}
            <template v-if="tel.pixel_format"> · {{ tel.pixel_format }}</template>
            <template v-if="tel.colormatrix"> · {{ tel.colormatrix }}</template>
          </span>
        </div>

        <div class="flex items-center justify-between gap-2">
          <span class="text-zinc-300/90 shrink-0">丢帧 / 音画同步</span>
          <span
            class="font-mono-tech truncate text-right"
            :class="tel.dropped_frames > 20 ? 'text-amber-300' : 'text-zinc-100'"
          >
            {{ tel.dropped_frames }} 渲染 · {{ tel.decoder_dropped }} 解码 ·
            {{ tel.avsync_ms >= 0 ? "+" : "" }}{{ tel.avsync_ms.toFixed(1) }}ms
          </span>
        </div>

        <div class="flex items-center justify-between gap-2">
          <span class="text-zinc-300/90 shrink-0">音频轨道</span>
          <span class="font-mono-tech text-zinc-100 truncate text-right">
            {{ tel.audio_info || "--" }}
          </span>
        </div>
      </div>
    </div>
  </div>
</template>
